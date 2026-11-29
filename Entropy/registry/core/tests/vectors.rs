//! vectors/kcr.json and vectors/seal.json, rebuilt byte for byte from their entries, and checked with
//! the device's own verifier (keepcrypt-core, test-registry).

use ed25519_dalek::{Signer, SigningKey, VerifyingKey};
use kcr_core::merkle::{Tree, root};
use kcr_core::snapshot::{HEADER_BYTES, Header, SIGNED_BYTES, Snapshot};
use kcr_core::{Day, Error, SealCode, merkle, proof, public_key_from_hex, snapshot, to_hex};
use serde_json::Value;
use sha2::{Digest, Sha256};

fn read(name: &str) -> Value {
    let path = format!("{}/../../vectors/{name}", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(path).expect("a vector file");
    serde_json::from_str(&text).expect("json")
}

fn text(v: &Value) -> &str {
    v.as_str().expect("a string")
}

fn hex(v: &Value) -> Vec<u8> {
    let (pairs, rest) = text(v).as_bytes().as_chunks::<2>();
    assert!(rest.is_empty());
    pairs
        .iter()
        .map(|pair| kcr_core::hex::<1>(pair).expect("hex")[0])
        .collect()
}

fn list(v: &Value) -> &Vec<Value> {
    v.as_array().expect("a list")
}

fn signing_key() -> SigningKey {
    SigningKey::from_bytes(&Sha256::digest(b"KCE/test/registry-key/v1").into())
}

fn key(doc: &Value) -> VerifyingKey {
    let key = public_key_from_hex(text(&doc["keys"]["test_registry"]["public_key_hex"]));
    let key = key.expect("the test key");
    assert_eq!(key, signing_key().verifying_key());
    key
}

#[test]
fn seal_tags() {
    let doc = read("seal.json");
    for case in list(&doc["vectors"]) {
        let code = SealCode::parse(text(&case["seal_code_hashed"]).as_bytes()).expect("a code");
        let tag = code.tag();
        assert_eq!(to_hex(&tag.0), text(&case["seal_tag_hex"]));
        assert_eq!(
            format!("{:05x}", tag.bucket()),
            text(&case["lookup_prefix"])
        );
        // As displayed, with dashes, it is refused.
        assert!(SealCode::parse(text(&case["seal_code"]).as_bytes()).is_err());
    }
}

#[test]
fn merkle_vectors() {
    let doc = read("kcr.json");
    let m = &doc["merkle"];
    for case in list(&m["empty_leaves"]) {
        let index = u32::try_from(case["bucket"].as_u64().expect("bucket")).expect("u32");
        assert_eq!(merkle::leaf(index, &[])[..], hex(&case["leaf_hex"]));
    }
    let array = |v: &Value| <[u8; 32]>::try_from(hex(v)).expect("32 bytes");
    let node = merkle::node(
        &array(&m["node"]["left_hex"]),
        &array(&m["node"]["right_hex"]),
    );
    assert_eq!(node, array(&m["node"]["node_hex"]));
    assert_eq!(root(&[]), array(&m["empty_root_hex"]));
    let limits = &doc["limits"];
    assert_eq!(limits["header_bytes"], HEADER_BYTES);
    assert_eq!(limits["signed_bytes"], SIGNED_BYTES);
    assert_eq!(limits["entry_bytes"], merkle::ENTRY_BYTES);
    assert_eq!(limits["max_entries"], snapshot::MAX_ENTRIES);
    assert_eq!(limits["max_snapshot_bytes"], snapshot::MAX_FILE_BYTES);
    assert_eq!(limits["proof_base_bytes"], proof::BASE_BYTES);
}

// Every valid snapshot is rebuilt from its entries, its number and its day, and signed again with the
// test seed; every other one is refused with its expected error.
#[test]
fn every_snapshot() {
    let doc = read("kcr.json");
    let key = key(&doc);
    let (mut valid, mut refused) = (0, 0);
    for case in list(&doc["snapshots"]) {
        let name = text(&case["name"]);
        let file = hex(&case["kcr_hex"]);
        let expect = &case["expect"];
        match Snapshot::verify(&file, &key) {
            Ok(snapshot) => {
                valid += 1;
                assert_eq!(expect["ok"], true, "{name}");
                let number = expect["number"].as_u64().expect("number");
                let day = u32::try_from(expect["date"].as_u64().expect("date")).expect("u32");
                let header =
                    Header::of_body(number, Day::new(day).expect("a date"), snapshot.entries)
                        .expect("a header");
                assert_eq!(header, snapshot.header, "{name}");
                let bytes = header.encode();
                let mut rebuilt = bytes.to_vec();
                rebuilt.extend(signing_key().sign(&bytes).to_bytes());
                rebuilt.extend(snapshot.entries.as_flattened());
                assert_eq!(rebuilt, file, "{name}");
                // The unsigned export of the same snapshot is accepted too.
                let mut unsigned = bytes.to_vec();
                unsigned.extend(snapshot.entries.as_flattened());
                assert_eq!(Snapshot::check_unsigned(&unsigned), Ok(snapshot), "{name}");
                let device = keepcrypt_core::verify_snapshot(&file).expect("the device's verifier");
                assert_eq!(device.number(), number, "{name}");
                assert_eq!(device.entry_count(), snapshot.entries.len(), "{name}");
            }
            Err(error) => {
                refused += 1;
                assert_eq!(expect["ok"], false, "{name}");
                assert_eq!(format!("{error:?}"), text(&expect["error"]), "{name}");
                assert!(keepcrypt_core::verify_snapshot(&file).is_err(), "{name}");
            }
        }
    }
    assert_eq!((valid, refused), (7, 34));
}

// Every valid proof given as bytes is rebuilt from the snapshot its header came from, and opened from
// its padded record; every other one is refused with its expected error. The UR cases are the
// device's decoder's.
#[test]
fn every_proof() {
    let doc = read("kcr.json");
    let key = key(&doc);
    let snapshots: Vec<Vec<u8>> = list(&doc["snapshots"])
        .iter()
        .filter(|case| case["expect"]["ok"] == true)
        .map(|case| hex(&case["kcr_hex"]))
        .collect();
    let (mut valid, mut refused, mut ur) = (0, 0, 0);
    for case in list(&doc["proofs"]) {
        let name = text(&case["name"]);
        let expect = &case["expect"];
        if case.get("kcp1_hex").is_none() {
            ur += 1;
            let device = keepcrypt_core::verify_bucket_proof_qr(text(&case["ur"]));
            assert_eq!(device.is_ok(), expect["ok"] == true, "{name}");
            continue;
        }
        let bytes = hex(&case["kcp1_hex"]);
        let device = keepcrypt_core::verify_bucket_proof(&bytes);
        match proof::verify(&bytes, &key) {
            Ok(checked) => {
                valid += 1;
                assert_eq!(expect["ok"], true, "{name}");
                assert_eq!(expect["k"], checked.entries.len(), "{name}");
                assert_eq!(device.map(|p| p.bucket()), Ok(checked.bucket), "{name}");
                let file = snapshots
                    .iter()
                    .find(|file| file[..SIGNED_BYTES] == bytes[4..4 + SIGNED_BYTES])
                    .expect("its snapshot");
                let snapshot = Snapshot::verify(file, &key).expect("valid");
                let signed = <&[u8; SIGNED_BYTES]>::try_from(&file[..SIGNED_BYTES]).expect("122");
                let tree = Tree::build(snapshot.entries).expect("a tree");
                assert_eq!(tree.root(), &snapshot.header.root, "{name}");
                let built = proof::build(signed, snapshot.entries, &tree, checked.bucket);
                assert_eq!(built.as_deref(), Ok(&bytes[..]), "{name}");
                let record = proof::record(signed, snapshot.entries, &tree, checked.bucket)
                    .expect("a record");
                assert_eq!(
                    record.len(),
                    proof::record_bytes(tree.largest_bucket()),
                    "{name}"
                );
                assert_eq!(proof::open_record(&record), Ok(&bytes[..]), "{name}");
                let mut dirty = record.clone();
                *dirty.last_mut().expect("a byte") = 1;
                assert_eq!(proof::open_record(&dirty), Err(Error::BadLength), "{name}");
                assert_eq!(
                    proof::open_record(&record[1..]),
                    Err(Error::BadLength),
                    "{name}"
                );
            }
            Err(error) => {
                refused += 1;
                assert_eq!(expect["ok"], false, "{name}");
                assert_eq!(format!("{error:?}"), text(&expect["error"]), "{name}");
                assert!(device.is_err(), "{name}");
            }
        }
    }
    assert!(
        valid >= 7 && refused >= 40 && ur >= 4,
        "{valid} {refused} {ur}"
    );
}

// A made-up body, in every kind of bucket (first, last, shared, alone): each built proof passes the
// device's verifier, and the record size is the same for all of them.
#[test]
fn any_buckets_proof_passes_the_devices_verifier() {
    let mut entries = Vec::new();
    for (a, b, c) in [
        (0, 0, 0),
        (0x2b, 0x81, 0x03),
        (0x2b, 0x81, 0x04),
        (0xff, 0xff, 0xff),
    ] {
        for n in 0..9 {
            let mut tag = [n; 16];
            tag[..3].copy_from_slice(&[a, b, c]);
            entries.push(snapshot::entry(&tag, u16::from(n) + 1));
        }
    }
    let header = Header::of_body(9, Day::new(20261129).expect("a date"), &entries).expect("ok");
    let bytes = header.encode();
    let mut signed = [0u8; SIGNED_BYTES];
    signed[..HEADER_BYTES].copy_from_slice(&bytes);
    signed[HEADER_BYTES..].copy_from_slice(&signing_key().sign(&bytes).to_bytes());
    let tree = Tree::build(&entries).expect("a tree");
    assert_eq!(tree.root(), &header.root);
    assert_eq!(tree.largest_bucket(), 18);
    for (bucket, k) in [
        (0, 9),
        (1, 0),
        (0x2b80f, 0),
        (0x2b810, 18),
        (0x80000, 0),
        (0xffffe, 0),
        (0xfffff, 9),
    ] {
        let record = proof::record(&signed, &entries, &tree, bucket).expect("a record");
        assert_eq!(record.len(), 2048);
        let bytes = proof::open_record(&record).expect("a proof");
        let device = keepcrypt_core::verify_bucket_proof(bytes).expect("the device's verifier");
        assert_eq!((device.bucket(), device.entry_count()), (bucket, k));
        assert_eq!(
            proof::verify(bytes, &signing_key().verifying_key()).map(|p| p.entries.len()),
            Ok(k)
        );
    }
    assert_eq!(
        proof::record(&signed, &entries, &tree, 1 << 20),
        Err(Error::BucketOutOfRange)
    );
}

#[test]
fn bodies_that_break_a_rule_have_no_header() {
    let day = Day::new(20261129).expect("a date");
    let a = snapshot::entry(&[1; 16], 1);
    let b = snapshot::entry(&[2; 16], 1);
    let of = |entries: &[_]| Header::of_body(1, day, entries).map(|h| h.count);
    assert_eq!(of(&[a, b]), Ok(2));
    assert_eq!(of(&[b, a]), Err(Error::Unsorted));
    assert_eq!(of(&[a, a]), Err(Error::Duplicate));
    assert_eq!(of(&[snapshot::entry(&[1; 16], 0)]), Err(Error::ZeroCount));
    assert_eq!(
        of(&vec![a; snapshot::MAX_ENTRIES + 1]),
        Err(Error::TooManyEntries)
    );
    assert_eq!(
        snapshot::total(&[a, snapshot::entry(&[3; 16], 65_535)]),
        65_536
    );
    assert_eq!(
        snapshot::file_name(day),
        "keepcrypt-registry-2026-11-29.kcr"
    );
    // One bucket with more entries than a proof can count.
    let crowded: Vec<_> = (0..65_536u32)
        .map(|n| {
            let mut tag = [0u8; 16];
            tag[12..].copy_from_slice(&n.to_be_bytes());
            snapshot::entry(&tag, 1)
        })
        .collect();
    assert!(Tree::build(&crowded[1..]).is_ok());
    assert!(matches!(Tree::build(&crowded), Err(Error::BucketTooLarge)));
}
