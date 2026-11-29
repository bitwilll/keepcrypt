//! The release-mode sweep (tasks/todo.md, M1 group 7 and M9; CLAUDE.md rule 10): a build without the
//! `test-registry` feature pins the production key, which signed nothing in vectors/kcr.json. So no
//! case there loads, valid, tampered or malformed, snapshot, proof bytes or go-ahead QR text, and
//! each one that is whole and well formed is refused for its signature. Its own test target with no
//! required features; in a build with `test-registry` it compiles to nothing (tests/kcr.rs runs
//! instead).
#![cfg(not(feature = "test-registry"))]

mod common;

use common::{hex, named, read, text};
use keepcrypt_core::{
    CoreError, SnapshotError, registry_key_is_test, verify_bucket_proof, verify_bucket_proof_qr,
    verify_snapshot,
};

/// Refused for its signature.
fn bad_signature(error: &CoreError) -> bool {
    matches!(error, CoreError::Snapshot(SnapshotError::BadSignature))
}

// A snapshot that verifies under the test key, and a proof cut from it, are refused: the production
// key did not sign them. A key is pinned, so the refusal is never for want of one.
#[test]
fn what_the_test_key_signed_is_refused() {
    let doc = read("kcr.json");
    match verify_snapshot(&hex(&named(&doc["snapshots"], "small")["kcr_hex"])) {
        Err(e) => assert!(bad_signature(&e), "{e}"),
        Ok(_) => panic!("a test snapshot loaded in a release build"),
    }
    match verify_bucket_proof(&hex(
        &named(&doc["proofs"], "clear-shared-prefix")["kcp1_hex"],
    )) {
        Err(e) => assert!(bad_signature(&e), "{e}"),
        Ok(_) => panic!("a test proof passed in a release build"),
    }
}

// A separate fact, true whatever key a release build pins: it is not a test-registry build, so no
// shell shows the test banner.
#[test]
fn a_release_build_is_not_a_test_registry_build() {
    assert!(!registry_key_is_test());
}

#[test]
fn no_kcr_json_case_passes() {
    let doc = read("kcr.json");
    let snapshots = doc["snapshots"].as_array().expect("snapshots");
    let proofs = doc["proofs"].as_array().expect("proofs");
    let mut signatures = 0;
    for case in snapshots.iter().chain(proofs) {
        let name = text(&case["name"]);
        let result = match (case["kcr_hex"].as_str(), case["ur"].as_str()) {
            (Some(_), _) => verify_snapshot(&hex(&case["kcr_hex"])).map(|_| ()),
            (None, Some(qr)) => verify_bucket_proof_qr(qr).map(|_| ()),
            (None, None) => verify_bucket_proof(&hex(&case["kcp1_hex"])).map(|_| ()),
        };
        let error = match result {
            Err(error) => error,
            Ok(()) => panic!("{name} passed in a release build"),
        };
        assert!(
            !matches!(error, CoreError::NoRegistryKey),
            "{name}: a key is pinned"
        );
        // What passes under the test key is whole: here its signature alone is wrong.
        if case["expect"]["ok"] == true {
            assert!(bad_signature(&error), "{name}: {error}");
            signatures += 1;
        }
    }
    assert!(signatures > 10, "{signatures} valid cases");
    // And empty input.
    assert!(verify_snapshot(&[]).is_err());
    assert!(verify_bucket_proof_qr("").is_err());
    assert_eq!(snapshots.len() + proofs.len(), 107);
}
