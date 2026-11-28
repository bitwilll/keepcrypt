//! The I2C extras' tests (tasks/todo.md, M8 Stage D), on a scripted bus that records every
//! transfer: each part is identified and configured before it is read, with exactly the
//! documented bytes; a sample goes straight into the caller's buffer; a part that is missing,
//! is another part, loses its settings or fails a transfer is a fault, with no retry.

use std::collections::VecDeque;
use std::io::ErrorKind;

use super::*;

#[derive(Debug, Clone, PartialEq, Eq)]
enum Transfer {
    Write(u8, Vec<u8>),
    Read(u8, u8, usize),
    Sleep(u16),
}

/// A bus that answers each read from its script, in order; a `None` answer, or a script that has
/// run out, fails the transfer. Writes fail from the `fail_write`th on (counted from 0).
#[derive(Default)]
struct Bus {
    answers: VecDeque<Option<Vec<u8>>>,
    fail_write: Option<usize>,
    writes: usize,
    seen: Vec<Transfer>,
}

impl Bus {
    fn answering(answers: &[Option<&[u8]>]) -> Self {
        Bus {
            answers: answers.iter().map(|a| a.map(<[u8]>::to_vec)).collect(),
            ..Bus::default()
        }
    }
}

impl I2cBus for Bus {
    fn write(&mut self, address: u8, bytes: &[u8]) -> io::Result<()> {
        self.seen.push(Transfer::Write(address, bytes.to_vec()));
        let failed = self.fail_write.is_some_and(|from| self.writes >= from);
        self.writes += 1;
        if failed {
            return Err(ErrorKind::Other.into());
        }
        Ok(())
    }

    fn read_register(&mut self, address: u8, register: u8, out: &mut [u8]) -> io::Result<()> {
        self.seen.push(Transfer::Read(address, register, out.len()));
        match self.answers.pop_front().flatten() {
            Some(bytes) if bytes.len() == out.len() => {
                out.copy_from_slice(&bytes);
                Ok(())
            }
            _ => Err(ErrorKind::Other.into()),
        }
    }

    fn sleep_ms(&mut self, ms: u16) {
        self.seen.push(Transfer::Sleep(ms));
    }
}

const MOTION_BYTES: [u8; 14] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14];

#[test]
fn the_motion_sensor_is_identified_woken_and_read_whole() {
    let mut bus = Bus::answering(&[Some(&[0x68]), Some(&MOTION_BYTES), Some(&[0xFF; 14])]);
    let mut motion = Motion::start(&mut bus).expect("an MPU-6050");
    let mut sample = [0u8; MOTION_SAMPLE];
    motion.read(&mut bus, &mut sample).expect("a sample");
    assert_eq!(sample, MOTION_BYTES);
    motion.read(&mut bus, &mut sample).expect("a sample");
    assert_eq!(sample, [0xFF; 14]);
    assert_eq!(
        bus.seen,
        [
            Transfer::Read(0x68, 0x75, 1),
            Transfer::Write(0x68, vec![0x6B, 0x01]),
            Transfer::Read(0x68, 0x3B, 14),
            Transfer::Read(0x68, 0x3B, 14),
        ]
    );
}

#[test]
fn another_part_at_the_motion_address_is_refused_before_any_write() {
    // 0x70 is an MPU-6500 and 0x71 an MPU-9250, which some GY-521 boards carry; 0x00 and 0xFF are
    // a bus held low or high.
    for identity in [0x00u8, 0x69, 0x70, 0x71, 0x72, 0x98, 0xFF] {
        let mut bus = Bus::answering(&[Some(&[identity])]);
        assert_eq!(
            Motion::start(&mut bus).map(|_| ()),
            Err(SensorFault::Motion)
        );
        assert_eq!(bus.seen, [Transfer::Read(0x68, 0x75, 1)], "{identity:#04x}");
    }
}

#[test]
fn a_missing_or_failing_motion_sensor_is_a_fault_with_no_retry() {
    let mut absent = Bus::answering(&[None]);
    assert_eq!(
        Motion::start(&mut absent).map(|_| ()),
        Err(SensorFault::Motion)
    );
    assert_eq!(absent.seen.len(), 1);

    let mut deaf = Bus {
        fail_write: Some(0),
        ..Bus::answering(&[Some(&[0x68])])
    };
    assert_eq!(
        Motion::start(&mut deaf).map(|_| ()),
        Err(SensorFault::Motion)
    );
    assert_eq!(deaf.seen.len(), 2);

    let mut unplugged = Bus::answering(&[Some(&[0x68]), Some(&MOTION_BYTES), None]);
    let mut motion = Motion::start(&mut unplugged).expect("an MPU-6050");
    let mut sample = [0u8; MOTION_SAMPLE];
    motion.read(&mut unplugged, &mut sample).expect("a sample");
    assert_eq!(
        motion.read(&mut unplugged, &mut sample),
        Err(SensorFault::Motion)
    );
    assert_eq!(unplugged.seen.len(), 4);
}

#[test]
fn the_microphone_is_configured_checked_and_read() {
    // The converter reports a conversion in progress in the top bit: either value is its settings.
    for status in [0x00u8, 0x80] {
        let kept = [0x42 | status, 0xE3];
        let mut bus = Bus::answering(&[Some(&kept), Some(&[0x12, 0x34]), Some(&[0xFE, 0xDC])]);
        let mut microphone = Microphone::start(&mut bus).expect("an ADS1115");
        let mut sample = [0u8; MICROPHONE_SAMPLE];
        microphone.read(&mut bus, &mut sample).expect("a sample");
        assert_eq!(sample, [0x12, 0x34]);
        microphone.read(&mut bus, &mut sample).expect("a sample");
        assert_eq!(sample, [0xFE, 0xDC]);
        assert_eq!(
            bus.seen,
            [
                Transfer::Write(0x48, vec![0x01, 0x42, 0xE3]),
                Transfer::Read(0x48, 0x01, 2),
                Transfer::Read(0x48, 0x00, 2),
                Transfer::Read(0x48, 0x00, 2),
            ]
        );
    }
}

#[test]
fn a_converter_that_did_not_keep_its_settings_is_refused() {
    // The power-on settings (0x8583), one wrong bit in each byte, and a bus held low or high.
    for kept in [
        [0x85u8, 0x83],
        [0x43, 0xE3],
        [0x42, 0xE2],
        [0, 0],
        [0xFF; 2],
    ] {
        let mut bus = Bus::answering(&[Some(&kept)]);
        assert_eq!(
            Microphone::start(&mut bus).map(|_| ()),
            Err(SensorFault::Microphone),
            "{kept:02x?}"
        );
        assert_eq!(bus.seen.len(), 2);
    }
}

#[test]
fn a_missing_or_failing_converter_is_a_fault_with_no_retry() {
    let mut deaf = Bus {
        fail_write: Some(0),
        ..Bus::default()
    };
    assert_eq!(
        Microphone::start(&mut deaf).map(|_| ()),
        Err(SensorFault::Microphone)
    );
    assert_eq!(deaf.seen.len(), 1);

    let mut absent = Bus::answering(&[None]);
    assert_eq!(
        Microphone::start(&mut absent).map(|_| ()),
        Err(SensorFault::Microphone)
    );
    assert_eq!(absent.seen.len(), 2);

    let mut unplugged = Bus::answering(&[Some(&[0x42, 0xE3]), None]);
    let mut microphone = Microphone::start(&mut unplugged).expect("an ADS1115");
    let mut sample = [0u8; MICROPHONE_SAMPLE];
    assert_eq!(
        microphone.read(&mut unplugged, &mut sample),
        Err(SensorFault::Microphone)
    );
    assert_eq!(unplugged.seen.len(), 3);
}

#[test]
fn nothing_touches_the_bus_before_a_first_read() {
    let sensors = I2cSensors::new(Bus::default());
    assert!(sensors.bus.seen.is_empty());
}

#[test]
fn a_motion_block_is_eight_samples_and_the_part_is_started_once() {
    let mut answers = vec![vec![0x68u8]];
    answers.extend((0..16u8).map(|n| vec![n; MOTION_SAMPLE]));
    let mut sensors = I2cSensors::new(Bus {
        answers: answers.into_iter().map(Some).collect(),
        ..Bus::default()
    });
    let mut block = [0u8; MOTION_BLOCK];
    for first in [0u8, 8] {
        sensors.read_motion(&mut block).expect("a block");
        for (n, sample) in (first..).zip(block.chunks(MOTION_SAMPLE)) {
            assert_eq!(sample, [n; MOTION_SAMPLE]);
        }
    }
    let mut want = vec![
        Transfer::Read(0x68, 0x75, 1),
        Transfer::Write(0x68, vec![0x6B, 0x01]),
        Transfer::Sleep(50),
    ];
    want.extend(vec![Transfer::Read(0x68, 0x3B, 14); 16]);
    assert_eq!(sensors.bus.seen, want);
}

#[test]
fn a_microphone_block_is_eight_fresh_conversions_and_the_part_is_started_once() {
    let mut answers = vec![vec![0x42u8, 0xE3]];
    answers.extend((0..16u8).map(|n| vec![n; MICROPHONE_SAMPLE]));
    let mut sensors = I2cSensors::new(Bus {
        answers: answers.into_iter().map(Some).collect(),
        ..Bus::default()
    });
    let mut block = [0u8; MICROPHONE_BLOCK];
    for first in [0u8, 8] {
        sensors.read_microphone(&mut block).expect("a block");
        for (n, sample) in (first..).zip(block.chunks(MICROPHONE_SAMPLE)) {
            assert_eq!(sample, [n; MICROPHONE_SAMPLE]);
        }
    }
    let mut want = vec![
        Transfer::Write(0x48, vec![0x01, 0x42, 0xE3]),
        Transfer::Read(0x48, 0x01, 2),
    ];
    for _ in 0..16 {
        want.extend([Transfer::Sleep(2), Transfer::Read(0x48, 0x00, 2)]);
    }
    assert_eq!(sensors.bus.seen, want);
}

#[test]
fn a_fault_part_way_through_a_block_is_the_fault_of_its_part() {
    let mut motion = I2cSensors::new(Bus::answering(&[Some(&[0x68]), Some(&MOTION_BYTES), None]));
    assert_eq!(
        motion.read_motion(&mut [0; MOTION_BLOCK]),
        Err(HalError::Motion)
    );
    let mut microphone =
        I2cSensors::new(Bus::answering(&[Some(&[0x42, 0xE3]), Some(&[1, 2]), None]));
    assert_eq!(
        microphone.read_microphone(&mut [0; MICROPHONE_BLOCK]),
        Err(HalError::Microphone)
    );
}

#[test]
fn a_part_whose_start_failed_is_never_read() {
    // Asked again (the app halts instead), it is identified again, never read as started.
    let mut motion = I2cSensors::new(Bus::answering(&[Some(&[0x70]), Some(&[0x70])]));
    let mut microphone = I2cSensors::new(Bus::answering(&[Some(&[0; 2]), Some(&[0; 2])]));
    for _ in 0..2 {
        assert_eq!(
            motion.read_motion(&mut [0; MOTION_BLOCK]),
            Err(HalError::Motion)
        );
        assert_eq!(
            microphone.read_microphone(&mut [0; MICROPHONE_BLOCK]),
            Err(HalError::Microphone)
        );
    }
    let identified = Transfer::Read(0x68, 0x75, 1);
    assert_eq!(motion.bus.seen, [identified.clone(), identified]);
    let read = |t: &Transfer| matches!(t, Transfer::Read(0x48, ADC_CONVERSION, _));
    assert!(!microphone.bus.seen.iter().any(read));
}
