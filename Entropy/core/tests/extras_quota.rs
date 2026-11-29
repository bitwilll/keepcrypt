//! Extras can never satisfy a quota (docs/build-plan.md, M8's gate; docs/design.md "Phase 2": "extras
//! proven unable to reduce output entropy"; tasks/todo.md, M8 Stage A).
//!
//! - On the Pi, no number, size or kind of `add_extra` call credits a bit: `credited_bits` stays 0 and
//!   `commit` is `QuotaUnmet`, also when the extras carry the very bytes a healthy hwrng stream would,
//!   and also one hwrng chunk short of the first credited window.
//! - Extras add nothing to a credit the hwrng has earned, and nothing to a phone's policy credit.
//! - Extras are mixed, never dropped and never in place of a record: every distinct extras transcript
//!   (kind, bytes, order, and how the bytes are split into records) gives its own commitment, each
//!   different from the commitment without extras.
//! - In dice-only mode an extra changes nothing.
//!
//! The streams are keepcrypt.json's source-substitution cases; no value here is random.

mod common;

use std::collections::BTreeSet;

use common::{hex, named, read, text};
use keepcrypt_core::{
    Collecting, CoreError, ExtraSource, HW_BYTES_NEEDED, Mode, Platform, SeedLength, Session,
    StubEntropy, StubSource, WipeProbe,
};

const EXTRAS: [ExtraSource; 4] = [
    ExtraSource::InputTiming,
    ExtraSource::Motion,
    ExtraSource::Camera,
    ExtraSource::Microphone,
];

/// keepcrypt.json's source-substitution case `name`: its OS bytes and its hwrng chunks, in order.
fn streams(name: &str) -> (Vec<u8>, Vec<Vec<u8>>) {
    let doc = read("keepcrypt.json");
    let case = named(&doc["source_substitution"], name);
    let chunks = case["events"]
        .as_array()
        .expect("events")
        .iter()
        .filter(|e| text(&e["kind"]) == "hwrng")
        .map(|e| hex(&e["data_hex"]))
        .collect();
    (hex(&case["os_hex"]), chunks)
}

fn session(platform: Platform, mode: Mode, os: &[u8]) -> Session<Collecting> {
    let stub = StubSource::new(StubEntropy::Fixed(os.to_vec()), &WipeProbe::new());
    Session::new_with_stub(SeedLength::Words12, mode, platform, stub, None).expect("a session")
}

fn unmet(session: Session<Collecting>) {
    assert_eq!(session.credited_bits(), 0);
    assert!(matches!(
        session.commit().map(|_| ()),
        Err(CoreError::QuotaUnmet)
    ));
}

#[test]
fn no_extra_of_any_kind_or_size_credits_the_pi() {
    let (os, _) = streams("pi");
    let mebibyte = vec![0xA5u8; 1 << 20];
    for source in EXTRAS {
        for len in [0usize, 1, 64, 512, 1536, 4096, 1 << 20] {
            let mut s = session(Platform::Pi, Mode::Mixed, &os);
            s.add_extra(source, &mebibyte[..len]);
            unmet(s);
        }
    }
    // Many records of every kind: 16,384 calls, 1 MiB in all.
    let mut s = session(Platform::Pi, Mode::Mixed, &os);
    for i in 0..4096usize {
        for source in EXTRAS {
            s.add_extra(source, &mebibyte[i..i + 64]);
            assert_eq!(s.credited_bits(), 0);
        }
    }
    assert_eq!(s.required_bits(), 512);
    unmet(s);
}

#[test]
fn a_healthy_hwrng_stream_sent_as_extras_credits_nothing() {
    let (os, chunks) = streams("pi");
    for source in EXTRAS {
        let mut s = session(Platform::Pi, Mode::Mixed, &os);
        for chunk in &chunks {
            s.add_extra(source, chunk);
        }
        s.add_extra(source, &chunks.concat());
        unmet(s);
    }
}

#[test]
fn extras_do_not_complete_a_window_the_hwrng_left_short() {
    let (os, chunks) = streams("pi");
    let mut s = session(Platform::Pi, Mode::Mixed, &os);
    // Every chunk but the one that would complete the first credited window.
    let mut fed = 0u64;
    let mut next = &chunks[0];
    for chunk in &chunks {
        next = chunk;
        if fed + chunk.len() as u64 >= HW_BYTES_NEEDED {
            break;
        }
        s = s.add_hw_samples(chunk).expect("healthy");
        fed += chunk.len() as u64;
    }
    assert!(fed > 0 && fed < HW_BYTES_NEEDED);
    for source in EXTRAS {
        s.add_extra(source, next);
        s.add_extra(source, &chunks.concat());
    }
    unmet(s);
}

#[test]
fn extras_add_nothing_to_an_earned_or_a_policy_credit() {
    let (os, chunks) = streams("pi");
    let mut plain = session(Platform::Pi, Mode::Mixed, &os);
    let mut mixed = session(Platform::Pi, Mode::Mixed, &os);
    for chunk in &chunks {
        plain = plain.add_hw_samples(chunk).expect("healthy");
        mixed = mixed.add_hw_samples(chunk).expect("healthy");
        for source in EXTRAS {
            mixed.add_extra(source, chunk);
        }
        assert_eq!(mixed.credited_bits(), plain.credited_bits());
    }
    assert!(plain.credited_bits() >= plain.required_bits());
    assert_eq!(mixed.required_bits(), plain.required_bits());

    let (os, _) = streams("phone");
    let mut phone = session(Platform::Phone, Mode::Mixed, &os);
    let before = (phone.credited_bits(), phone.required_bits());
    for source in EXTRAS {
        phone.add_extra(source, &[0x5A; 4096]);
    }
    assert_eq!((phone.credited_bits(), phone.required_bits()), before);
    assert_eq!(before, (256, 256));
}

/// The commitment of a phone session (its quota is met by policy) after `transcript`.
fn commitment(os: &[u8], transcript: &[(ExtraSource, &[u8])]) -> [u8; 32] {
    let mut s = session(Platform::Phone, Mode::Mixed, os);
    for (source, bytes) in transcript {
        s.add_extra(*source, bytes);
    }
    s.commit()
        .expect("committed")
        .commitment()
        .expect("C in Mixed mode")
}

#[test]
fn every_extras_transcript_has_its_own_commitment() {
    let (os, _) = streams("phone");
    let mut transcripts: Vec<Vec<(ExtraSource, &[u8])>> = vec![vec![]];
    for source in EXTRAS {
        // Each split of the same bytes is its own transcript (the records carry their lengths).
        transcripts.push(vec![(source, b"ab")]);
        transcripts.push(vec![(source, b"a"), (source, b"b")]);
        transcripts.push(vec![(source, b"ba")]);
        transcripts.push(vec![(source, &[0u8; 64])]);
        transcripts.push(vec![(source, &[0u8; 65])]);
    }
    // Order between kinds.
    transcripts.push(vec![
        (ExtraSource::Camera, b"x"),
        (ExtraSource::Microphone, b"y"),
    ]);
    transcripts.push(vec![
        (ExtraSource::Microphone, b"y"),
        (ExtraSource::Camera, b"x"),
    ]);
    let seen: BTreeSet<[u8; 32]> = transcripts.iter().map(|t| commitment(&os, t)).collect();
    assert_eq!(seen.len(), transcripts.len());
    // The same transcript twice is the same commitment: the extras are data, not a second source
    // of randomness.
    assert_eq!(
        commitment(&os, &transcripts[2]),
        commitment(&os, &transcripts[2])
    );
    // Empty data writes no record (keepcrypt.json's "empty-record-skipped"): it can add nothing and
    // take nothing away.
    for source in EXTRAS {
        assert_eq!(commitment(&os, &[(source, b"")]), commitment(&os, &[]));
        assert_eq!(
            commitment(&os, &[(source, b""), (source, b"ab"), (source, b"")]),
            commitment(&os, &[(source, b"ab")])
        );
    }
}

#[test]
fn dice_only_ignores_extras() {
    let mut s = session(Platform::Pi, Mode::DiceOnly, &[]);
    for source in EXTRAS {
        s.add_extra(source, &[0xFF; 1024]);
    }
    assert_eq!((s.credited_bits(), s.required_bits()), (0, 0));
    assert!(s.commit().expect("committed").commitment().is_none());
}
