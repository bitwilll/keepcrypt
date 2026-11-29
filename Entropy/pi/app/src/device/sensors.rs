//! The I2C extras (docs/diy-hardware.md; docs/pi-firmware.md "Phase-2 sensors"; tasks/todo.md, M8
//! Stage D): the motion sensor (GY-521, an MPU-6050 at 0x68) and the microphone (a MAX4466 read
//! through an ADS1115 at 0x48), both on the Pi's I2C bus 1.
//!
//! - Pure: every transfer and pause goes through an `I2cBus`, which the Linux glue implements over
//!   rppal and the tests script. This file does no I/O of its own.
//! - A part is first spoken to when `I2cSensors` first reads it, which the app does only once
//!   Settings has switched it on: with both switches off the bus is never touched.
//! - Uncredited: the samples are raw register bytes for `Session::add_extra`. Nothing here counts,
//!   estimates or tests their entropy, and no caller may credit them (core gives no way to).
//! - Fail closed (rule 3): a part that does not answer, answers as another part, or fails a
//!   transfer is a `SensorFault`; there is no retry, no default sample and no substitute. A part is
//!   read only after `start` has identified and configured it.
//! - Each sample is read straight into the caller's buffer, which the caller wipes: nothing is
//!   held here.

use std::io;

use keepcrypt_pi::hal::{HalError, MICROPHONE_BLOCK, MOTION_BLOCK};

#[cfg(test)]
mod tests;

/// The MPU-6050's address with AD0 at GND.
pub const MOTION_ADDRESS: u8 = 0x68;
/// WHO_AM_I: reads 0x68 on an MPU-6050.
const MOTION_WHO_AM_I: u8 = 0x75;
const MOTION_IDENTITY: u8 = 0x68;
/// PWR_MGMT_1: 0x01 wakes the part (it powers up asleep) on the X gyroscope's clock.
const MOTION_POWER: u8 = 0x6B;
const MOTION_AWAKE: u8 = 0x01;
/// The gyroscope's start-up time after waking is 30 ms: a sample taken sooner reads as zeros.
const MOTION_WAKE_MS: u16 = 50;
/// ACCEL_XOUT_H, the first of 14 data registers: acceleration, temperature, rotation.
const MOTION_DATA: u8 = 0x3B;
/// One motion sample: registers 0x3B to 0x48, as the part gives them.
pub const MOTION_SAMPLE: usize = 14;

/// The ADS1115's address with ADDR at GND.
pub const MICROPHONE_ADDRESS: u8 = 0x48;
const ADC_CONVERSION: u8 = 0x00;
const ADC_CONFIG: u8 = 0x01;
/// Input A0 against GND, full scale 4.096 V (the amplifier's output sits at half of 3.3 V and may
/// swing to either rail), continuous conversion, 860 samples a second, comparator off.
const ADC_SETTINGS: [u8; 2] = [0x42, 0xE3];
/// One conversion at 860 samples a second takes 1.2 ms: read sooner, the last one is read again.
const ADC_CONVERSION_MS: u16 = 2;
/// The config register's top bit reports a conversion in progress, not a setting.
const ADC_STATUS_BIT: u8 = 0x80;
/// One microphone sample: the conversion register, as the part gives it.
pub const MICROPHONE_SAMPLE: usize = 2;

/// Which part failed. Fixed and without a payload, so no fault carries a sample (rule 5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SensorFault {
    /// The motion sensor did not answer, is not an MPU-6050, or failed a transfer.
    Motion,
    /// The microphone's converter did not answer, did not keep its settings, or failed a transfer.
    Microphone,
}

/// The I2C bus. The Linux glue implements it over `/dev/i2c-1`; the tests script it.
pub trait I2cBus {
    /// Writes `bytes` to the part at `address`.
    fn write(&mut self, address: u8, bytes: &[u8]) -> io::Result<()>;
    /// Writes `register` to the part at `address`, then reads exactly `out.len()` bytes into `out`.
    fn read_register(&mut self, address: u8, register: u8, out: &mut [u8]) -> io::Result<()>;
    /// Waits `ms` milliseconds.
    fn sleep_ms(&mut self, ms: u16);
}

/// The two parts on one bus, each started on its first read. A fault is the app's to halt on
/// (`HalError::Motion`, `HalError::Microphone`); a part whose start failed is not marked started,
/// so nothing here can read past it.
#[derive(Debug)]
pub struct I2cSensors<B> {
    bus: B,
    motion: Option<Motion>,
    microphone: Option<Microphone>,
}

impl<B: I2cBus> I2cSensors<B> {
    pub fn new(bus: B) -> Self {
        I2cSensors {
            bus,
            motion: None,
            microphone: None,
        }
    }

    /// Fills `block` with whole motion samples, in order.
    pub fn read_motion(&mut self, block: &mut [u8; MOTION_BLOCK]) -> Result<(), HalError> {
        let motion = match &mut self.motion {
            Some(motion) => motion,
            none => {
                let started = Motion::start(&mut self.bus).map_err(|_| HalError::Motion)?;
                self.bus.sleep_ms(MOTION_WAKE_MS);
                none.insert(started)
            }
        };
        let (samples, rest) = block.as_chunks_mut::<MOTION_SAMPLE>();
        if !rest.is_empty() {
            return Err(HalError::Motion);
        }
        for sample in samples {
            motion
                .read(&mut self.bus, sample)
                .map_err(|_| HalError::Motion)?;
        }
        Ok(())
    }

    /// Fills `block` with whole microphone samples, in order, each of a fresh conversion.
    pub fn read_microphone(&mut self, block: &mut [u8; MICROPHONE_BLOCK]) -> Result<(), HalError> {
        let microphone = match &mut self.microphone {
            Some(microphone) => microphone,
            none => {
                let started = Microphone::start(&mut self.bus).map_err(|_| HalError::Microphone)?;
                none.insert(started)
            }
        };
        let (samples, rest) = block.as_chunks_mut::<MICROPHONE_SAMPLE>();
        if !rest.is_empty() {
            return Err(HalError::Microphone);
        }
        for sample in samples {
            self.bus.sleep_ms(ADC_CONVERSION_MS);
            microphone
                .read(&mut self.bus, sample)
                .map_err(|_| HalError::Microphone)?;
        }
        Ok(())
    }
}

// A block is whole samples: the remainders above are always empty.
const _: () = assert!(MOTION_BLOCK.is_multiple_of(MOTION_SAMPLE));
const _: () = assert!(MICROPHONE_BLOCK.is_multiple_of(MICROPHONE_SAMPLE));

/// The motion sensor, identified and awake. Only `start` makes one.
#[derive(Debug)]
pub struct Motion(());

impl Motion {
    /// Checks that the part at 0x68 is an MPU-6050 and wakes it.
    pub fn start<B: I2cBus>(bus: &mut B) -> Result<Self, SensorFault> {
        let mut identity = [0u8; 1];
        bus.read_register(MOTION_ADDRESS, MOTION_WHO_AM_I, &mut identity)
            .map_err(|_| SensorFault::Motion)?;
        if identity != [MOTION_IDENTITY] {
            return Err(SensorFault::Motion);
        }
        bus.write(MOTION_ADDRESS, &[MOTION_POWER, MOTION_AWAKE])
            .map_err(|_| SensorFault::Motion)?;
        Ok(Motion(()))
    }

    /// Reads one sample, straight into `sample`. On a fault `sample` may hold part of one: the
    /// caller wipes it and stops the session.
    pub fn read<B: I2cBus>(
        &mut self,
        bus: &mut B,
        sample: &mut [u8; MOTION_SAMPLE],
    ) -> Result<(), SensorFault> {
        bus.read_register(MOTION_ADDRESS, MOTION_DATA, sample)
            .map_err(|_| SensorFault::Motion)
    }
}

/// The microphone's converter, configured and converting. Only `start` makes one.
#[derive(Debug)]
pub struct Microphone(());

impl Microphone {
    /// Writes the converter's settings and checks that it kept them.
    pub fn start<B: I2cBus>(bus: &mut B) -> Result<Self, SensorFault> {
        bus.write(
            MICROPHONE_ADDRESS,
            &[ADC_CONFIG, ADC_SETTINGS[0], ADC_SETTINGS[1]],
        )
        .map_err(|_| SensorFault::Microphone)?;
        let mut kept = [0u8; 2];
        bus.read_register(MICROPHONE_ADDRESS, ADC_CONFIG, &mut kept)
            .map_err(|_| SensorFault::Microphone)?;
        if [kept[0] & !ADC_STATUS_BIT, kept[1]] != ADC_SETTINGS {
            return Err(SensorFault::Microphone);
        }
        Ok(Microphone(()))
    }

    /// Reads one sample, straight into `sample`. On a fault `sample` may hold part of one: the
    /// caller wipes it and stops the session.
    pub fn read<B: I2cBus>(
        &mut self,
        bus: &mut B,
        sample: &mut [u8; MICROPHONE_SAMPLE],
    ) -> Result<(), SensorFault> {
        bus.read_register(MICROPHONE_ADDRESS, ADC_CONVERSION, sample)
            .map_err(|_| SensorFault::Microphone)
    }
}
