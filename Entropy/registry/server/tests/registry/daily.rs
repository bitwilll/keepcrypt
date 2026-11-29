//! The day: registrations, export, signing, install, and what is then served, checked with the
//! device's own verifier and an independent log reference.

use crate::common::{Site, TODAY, body, code, count, key_of, nonce, origin, public, tag, test_key};
use axum::http::StatusCode;
use ed25519_dalek::Signer;
use kcr_core::note::{self, Checkpoint};
use kcr_core::snapshot::{HEADER_BYTES, Header, SIGNED_BYTES, Snapshot};
use kcr_core::{Error as CoreError, Hash, proof};
use kcr_server::{Error, operate};
use keepcrypt_core::{CheckError, SealTag};
use sha2::{Digest, Sha256};

const CODE: &str = "JXP3RDXYACJZ1NAX3RGQDJCJJN";

/// RFC 6962's MTH over leaf inputs, written directly.
fn mth(entries: &[[u8; 36]]) -> Hash {
    let sha = |parts: &[&[u8]]| -> Hash { Sha256::digest(parts.concat()).into() };
    match entries.len() {
        0 => sha(&[]),
        1 => sha(&[&[0], &entries[0]]),
        n => {
            let mut k = 1;
            while 2 * k < n {
                k *= 2;
            }
            sha(&[&[1], &mth(&entries[..k]), &mth(&entries[k..])])
        }
    }
}

// The whole path of a duplicate seed.
#[test]
fn a_duplicate_seed_is_found_by_the_device() {
    let site = Site::new();
    assert_eq!(count(&site.register(CODE, 0)), "{\"count\":1}");
    assert_eq!(count(&site.register(&code(1), 0)), "{\"count\":1}");
    let again = nonce(CODE, TODAY, 0) + 1;
    assert_eq!(count(&site.register(CODE, again)), "{\"count\":2}");
    let signed = site.signed("day1", TODAY);
    site.install(&signed).expect("installed");
    // The running server serves it after a reload, not before.
    assert_eq!(
        site.get("/v1/proof/2b810").status,
        StatusCode::SERVICE_UNAVAILABLE
    );
    site.registry.reload().expect("reloaded");

    let answer = site.get("/v1/proof/2b810");
    assert_eq!(answer.status, StatusCode::OK);
    assert_eq!(answer.headers["cache-control"], "public, max-age=3600");
    assert_eq!(answer.headers["content-type"], "application/octet-stream");
    let bytes = proof::open_record(&answer.body).expect("a record");
    let device = keepcrypt_core::verify_bucket_proof(bytes).expect("the device's verifier");
    let found = device
        .lookup(&SealTag::from_bytes(tag(CODE).0))
        .expect("its bucket");
    assert_eq!(found.map(|c| c.get()), Some(2));
    let clear = SealTag::from_bytes({
        let mut t = tag(CODE).0;
        t[15] ^= 1;
        t
    });
    assert_eq!(device.lookup(&clear), Ok(None));
    let elsewhere = SealTag::from_bytes(tag(&code(1)).0);
    assert_eq!(device.lookup(&elsewhere), Err(CheckError::WrongBucket));

    // The snapshot, as published.
    let answer = site.get("/v1/snapshot/latest");
    assert_eq!(
        answer.headers["content-disposition"],
        "attachment; filename=\"keepcrypt-registry-2026-11-29.kcr\""
    );
    let snapshot = keepcrypt_core::verify_snapshot(&answer.body).expect("the device's verifier");
    assert_eq!((snapshot.number(), snapshot.entry_count()), (1, 2));
    assert_eq!(
        snapshot
            .lookup(&SealTag::from_bytes(tag(CODE).0))
            .map(|c| c.get()),
        Some(2)
    );
    let file = std::fs::read(signed.join("keepcrypt-registry-2026-11-29.kcr")).expect("read");
    assert_eq!(file, answer.body);

    // A registration after the export is in the next snapshot, not in this one's log.
    assert_eq!(count(&site.register(&code(2), 0)), "{\"count\":1}");
    assert_eq!(
        site.get("/log/tile/entries/000.p/4").status,
        StatusCode::NOT_FOUND
    );
    // The log: the checkpoint's root over the served entries, by the reference, and every count.
    let checkpoint = site.get("/log/checkpoint");
    assert_eq!(
        checkpoint.headers["content-type"],
        "text/plain; charset=utf-8"
    );
    let text = String::from_utf8(checkpoint.body).expect("text");
    let head = note::verify_checkpoint(&text, &origin(), &public()).expect("a checkpoint");
    let entries = entries_of(&site.get("/log/tile/entries/000.p/3").body);
    assert_eq!((head.size, head.root), (3, mth(&entries)));
    let twice = entries.iter().filter(|e| e[..32] == tag(CODE).0).count();
    assert_eq!(twice, 2);
    assert!(entries.iter().all(|e| e[32..] == TODAY.to_be_bytes()));
}

fn entries_of(bundle: &[u8]) -> Vec<[u8; 36]> {
    let (entries, rest) = bundle.as_chunks::<38>();
    assert!(rest.is_empty());
    entries
        .iter()
        .map(|entry| {
            assert_eq!(entry[..2], [0, 36]);
            entry[2..].try_into().expect("36 bytes")
        })
        .collect()
}

// Every bucket's answer has the same status, headers and length, whatever it holds.
#[test]
fn answers_have_one_size() {
    let site = Site::new();
    for n in 0..4 {
        site.register(&code(n), 0);
    }
    let mut tags = Vec::new();
    let fill = site.sql();
    for n in 0..20u8 {
        let mut t = [n; 32];
        t[..3].copy_from_slice(&[0x77, 0x77, 0x70 | (n % 16)]);
        fill.execute("INSERT INTO tags VALUES (?1, 1, 20261129)", [t])
            .expect("a tag");
        let next: i64 = fill
            .query_row("SELECT max(position) + 1 FROM log", [], |r| r.get(0))
            .expect("next");
        fill.execute(
            "INSERT INTO log VALUES (?1, ?2, 20261129)",
            rusqlite::params![next, t],
        )
        .expect("an entry");
        tags.push(t);
    }
    site.install(&site.signed("day1", TODAY))
        .expect("installed");
    site.registry.reload().expect("reloaded");
    let mut seen = Vec::new();
    for prefix in [
        "00000",
        "2b810",
        "77777",
        "77778",
        "fffff",
        &format!("{:05x}", tag(&code(1)).bucket()),
    ] {
        let answer = site.get(&format!("/v1/proof/{prefix}"));
        assert_eq!(answer.status, StatusCode::OK);
        let bytes = proof::open_record(&answer.body).expect("a record");
        let device = keepcrypt_core::verify_bucket_proof(bytes).expect("verified");
        assert_eq!(format!("{:05x}", device.bucket()), prefix);
        seen.push((answer.body.len(), format!("{:?}", answer.headers)));
    }
    assert!(seen.iter().all(|one| one == &seen[0]));
    // 4 + 771 + 18 * 20 = 1,135, so F is 2,048.
    assert_eq!(seen[0].0, 2048);
}

// Tiles at a size with whole and partial tiles of levels 0 and 1, against the reference.
#[test]
fn tiles() {
    let site = Site::new();
    let total = 256 * 3 + 5u32;
    let mut db = site.sql();
    let fill = db.transaction().expect("a transaction");
    let mut entries = Vec::new();
    for n in 0..total {
        let t: Hash = Sha256::digest(n.to_be_bytes()).into();
        let day = 20261101 + n % 28;
        fill.execute(
            "INSERT INTO tags VALUES (?1, 1, ?2)",
            rusqlite::params![t, day],
        )
        .expect("a tag");
        fill.execute(
            "INSERT INTO log VALUES (?1, ?2, ?3)",
            rusqlite::params![n, t, day],
        )
        .expect("an entry");
        let mut entry = [0u8; 36];
        entry[..32].copy_from_slice(&t);
        entry[32..].copy_from_slice(&day.to_be_bytes());
        entries.push(entry);
    }
    fill.commit().expect("committed");
    site.install(&site.signed("day1", TODAY))
        .expect("installed");
    site.registry.reload().expect("reloaded");
    let get = |path: &str| {
        let answer = site.get(&format!("/log/tile/{path}"));
        let found = answer.status == StatusCode::OK;
        assert!(found || (answer.status == StatusCode::NOT_FOUND && answer.body.is_empty()));
        if found {
            assert_eq!(
                answer.headers["cache-control"],
                "public, max-age=31536000, immutable"
            );
        }
        found.then_some(answer.body)
    };
    for (tile, from, to) in [
        ("000", 0, 256),
        ("002", 512, 768),
        ("003.p/5", 768, 773),
        ("003.p/1", 768, 769),
        ("000.p/255", 0, 255),
    ] {
        let leaves: Vec<u8> = entries[from..to].iter().flat_map(|e| mth(&[*e])).collect();
        assert_eq!(get(&format!("0/{tile}")), Some(leaves), "{tile}");
        let bundle = get(&format!("entries/{tile}")).expect("a bundle");
        assert_eq!(entries_of(&bundle), entries[from..to], "{tile}");
    }
    let runs: Vec<Hash> = (0..3)
        .map(|n| mth(&entries[256 * n..256 * (n + 1)]))
        .collect();
    assert_eq!(get("1/000.p/3"), Some(runs.concat()));
    assert_eq!(get("1/000.p/1"), Some(runs[0].to_vec()));
    for none in [
        "0/003",
        "0/003.p/6",
        "0/004.p/1",
        "1/000",
        "1/000.p/4",
        "2/000.p/1",
        "entries/003",
        "entries/x001/000",
        "6/000",
    ] {
        assert_eq!(get(none), None, "{none}");
    }
    let text = String::from_utf8(site.get("/log/checkpoint").body).expect("text");
    let head = note::verify_checkpoint(&text, &origin(), &public());
    assert_eq!(
        head,
        Ok(Checkpoint {
            size: u64::from(total),
            root: mth(&entries)
        })
    );
}

#[test]
fn install_refuses_what_is_not_the_next_verified_day() {
    let site = Site::new();
    site.register(CODE, 0);
    let day1 = site.signed("day1", TODAY);
    site.register(&code(1), 0);
    let day2 = site.signed("day2", 20261130);
    let same_day = site.signed("same-day", 20261130);
    site.register(&code(2), 0);
    let day3 = site.signed("day3", 20261201);

    let name = |day: &str| format!("keepcrypt-registry-2026-{day}.kcr");
    let mixed = |title: &str, kcr: &std::path::Path, file: &str, note: &std::path::Path| {
        let dir = site.dir.join(title);
        std::fs::create_dir(&dir).expect("made");
        std::fs::copy(kcr.join(file), dir.join(file)).expect("copied");
        std::fs::copy(note.join("checkpoint"), dir.join("checkpoint")).expect("copied");
        dir
    };
    // Another day's checkpoint, either way round.
    let a = mixed("mixed-a", &day1, &name("11-29"), &day2);
    assert_eq!(site.install(&a), Err(Error::Unpaired));
    let b = mixed("mixed-b", &day2, &name("11-30"), &day1);
    assert_eq!(site.install(&b), Err(Error::Unpaired));
    // Another key's signatures.
    assert_eq!(
        operate::install(
            &site.data(),
            &day1,
            &key_of("KCE/test/other-key/v1").verifying_key()
        ),
        Err(Error::Refused(CoreError::BadSignature))
    );
    // A flipped byte of the snapshot, then of the checkpoint.
    for (file, at) in [
        (name("11-29"), 60),
        (name("11-29"), 125),
        ("checkpoint".to_owned(), 30),
        ("checkpoint".to_owned(), 140),
    ] {
        let dir = mixed(&format!("flip-{file}-{at}"), &day1, &name("11-29"), &day1);
        let mut bytes = std::fs::read(dir.join(&file)).expect("read");
        bytes[at] ^= 1;
        std::fs::write(dir.join(&file), bytes).expect("written");
        assert!(
            matches!(site.install(&dir), Err(Error::Refused(_))),
            "{file} {at}"
        );
    }
    // Two snapshots, and none.
    let two = mixed("two", &day1, &name("11-29"), &day1);
    std::fs::copy(day2.join(name("11-30")), two.join(name("11-30"))).expect("copied");
    assert_eq!(site.install(&two), Err(Error::Unpaired));
    assert_eq!(
        site.install(&site.dir.join("day1-export")),
        Err(Error::Read)
    );
    // A signed checkpoint of another log with the same size.
    let forged = mixed("forged", &day1, &name("11-29"), &day1);
    let text = Checkpoint {
        size: 1,
        root: [7; 32],
    }
    .text(&origin())
    .expect("text");
    let signature = test_key().sign(text.as_bytes()).to_bytes();
    let signed = note::signed(&text, "registry.test/log", &public(), &signature).expect("a note");
    std::fs::write(forged.join("checkpoint"), signed).expect("written");
    assert_eq!(
        site.install(&forged),
        Err(Error::Refused(CoreError::LogMismatch))
    );
    // Nothing of these was installed.
    assert_eq!(
        std::fs::read_dir(site.data().join("installed"))
            .expect("listed")
            .count(),
        0
    );

    site.install(&day2).expect("installed");
    // Smaller than the installed log, then no newer.
    assert_eq!(
        site.install(&day1),
        Err(Error::Refused(CoreError::LogMismatch))
    );
    for old in [&day2, &same_day] {
        assert_eq!(site.install(old), Err(Error::NotNewer));
    }
    site.registry.reload().expect("reloaded");
    assert_eq!(
        site.get("/v1/snapshot/latest").body,
        std::fs::read(day2.join(name("11-30"))).expect("read")
    );
    // Left by an install that stopped before its commit: not served, and replaced.
    let left = site.data().join("installed").join("4");
    std::fs::create_dir(&left).expect("made");
    std::fs::write(left.join("snapshot.kcr"), "x").expect("written");
    site.registry.reload().expect("reloaded");
    site.install(&day3).expect("installed");
    site.registry.reload().expect("reloaded");
    assert_eq!(
        site.get("/v1/snapshot/latest").body,
        std::fs::read(day3.join(name("12-01"))).expect("read")
    );
    let kept: Vec<_> = std::fs::read_dir(site.data().join("installed"))
        .expect("listed")
        .map(|d| d.expect("one").file_name())
        .collect();
    assert_eq!(kept, ["4"]);
}

// A log rewritten after a checkpoint: nothing can be installed over it, even a pair signed for it.
#[test]
fn a_rewritten_log_is_refused() {
    let site = Site::new();
    site.register(CODE, 0);
    site.register(&code(1), 0);
    site.install(&site.signed("day1", TODAY))
        .expect("installed");
    let db = site.sql();
    assert!(db.execute("UPDATE log SET day = 20261128", []).is_err());
    assert!(db.execute("DELETE FROM log", []).is_err());
    db.execute_batch(
        "DROP TRIGGER log_is_append_only_update; UPDATE log SET day = 20261128 WHERE position = 0;",
    )
    .expect("rewritten");
    let day2 = site.signed("day2", 20261130);
    assert_eq!(
        site.install(&day2),
        Err(Error::Refused(CoreError::LogMismatch))
    );
    // The running server still has the first day; a reload now refuses it, and serves nothing.
    assert!(site.registry.reload().is_err());
    assert_eq!(
        site.get("/v1/proof/2b810").status,
        StatusCode::SERVICE_UNAVAILABLE
    );
}

// Damaged installed files: a reload serves nothing, and a start refuses.
#[test]
fn damaged_files_are_never_served() {
    let site = Site::new();
    site.register(CODE, 0);
    site.install(&site.signed("day1", TODAY))
        .expect("installed");
    site.registry.reload().expect("reloaded");
    let file = site.data().join("installed").join("1").join("snapshot.kcr");
    let good = std::fs::read(&file).expect("read");
    let mut bad = good.clone();
    bad[130] ^= 1;
    std::fs::write(&file, bad).expect("written");
    assert_eq!(
        site.registry.reload(),
        Err(Error::Refused(CoreError::RootMismatch))
    );
    for path in [
        "/v1/proof/2b810",
        "/v1/snapshot/latest",
        "/log/checkpoint",
        "/log/tile/0/000.p/1",
    ] {
        assert_eq!(
            site.get(path).status,
            StatusCode::SERVICE_UNAVAILABLE,
            "{path}"
        );
    }
    assert!(operate::load(&site.data(), &public()).is_err());
    // Registrations go on.
    assert_eq!(count(&site.register(&code(1), 0)), "{\"count\":1}");
    std::fs::write(&file, good).expect("written");
    site.registry.reload().expect("reloaded");
    assert_eq!(site.get("/v1/proof/2b810").status, StatusCode::OK);
}

#[test]
fn exports() {
    let site = Site::new();
    // An empty registry exports an empty snapshot and an empty log's checkpoint.
    site.export("empty", TODAY).expect("exported");
    let empty = std::fs::read(site.dir.join("empty").join("unsigned.kcr")).expect("read");
    let header = Header::of_body(1, crate::common::day(TODAY), &[]).expect("a header");
    assert_eq!(empty, header.encode());
    assert_eq!(empty.len(), HEADER_BYTES);
    let text =
        std::fs::read_to_string(site.dir.join("empty").join("unsigned.checkpoint")).expect("read");
    assert_eq!(
        text,
        "registry.test/log\n0\n47DEQpj8HBSa+/TImW+5JCeuQeRkm5NMpJWZG3hSuFU=\n"
    );
    // Numbers are never used twice, and nothing is overwritten.
    assert_eq!(site.export("empty", TODAY), Err(Error::Write));
    site.register(CODE, 0);
    site.export("next", TODAY).expect("exported");
    let next = std::fs::read(site.dir.join("next").join("unsigned.kcr")).expect("read");
    let next = Snapshot::check_unsigned(&next).expect("checked");
    assert_eq!((next.header.number, next.entries.len()), (3, 1));
    // Two tags with the same first 16 bytes: one entry, both counts.
    let mut twin = tag(CODE).0;
    twin[31] ^= 1;
    let db = site.sql();
    db.execute("INSERT INTO tags VALUES (?1, 5, 20261129)", [twin])
        .expect("a tag");
    assert_eq!(site.export("short", TODAY), Err(Error::CountsMismatch));
    for position in 1..6 {
        db.execute(
            "INSERT INTO log VALUES (?1, ?2, 20261129)",
            rusqlite::params![position, twin],
        )
        .expect("an entry");
    }
    site.export("twins", TODAY).expect("exported");
    let twins = std::fs::read(site.dir.join("twins").join("unsigned.kcr")).expect("read");
    let twins = Snapshot::check_unsigned(&twins).expect("checked");
    assert_eq!(
        twins.entries,
        [kcr_core::snapshot::entry(&tag(CODE).short(), 6)]
    );
    // A gap in the log.
    db.execute("INSERT INTO log VALUES (9, ?1, 20261129)", [twin])
        .expect("an entry");
    assert_eq!(site.export("gap", TODAY), Err(Error::Database));
}

// The largest snapshot there can be: its file, its check, and F.
#[test]
fn the_largest_snapshot() {
    use kcr_core::merkle::Tree;
    let mut entries: Vec<_> = (0..kcr_core::snapshot::MAX_ENTRIES as u32)
        .map(|n| {
            let digest: Hash = Sha256::digest(n.to_be_bytes()).into();
            kcr_core::snapshot::entry(&digest[..16].try_into().expect("16"), 1)
        })
        .collect();
    entries.sort();
    let header = Header::of_body(1, crate::common::day(TODAY), &entries)
        .expect("a header")
        .encode();
    let mut file = header.to_vec();
    file.extend(test_key().sign(&header).to_bytes());
    file.extend(entries.as_flattened());
    assert_eq!(file.len(), kcr_core::snapshot::MAX_FILE_BYTES);
    let checked = Snapshot::verify(&file, &public()).expect("verified");
    let tree = Tree::build(checked.entries).expect("a tree");
    let signed = <&[u8; SIGNED_BYTES]>::try_from(&file[..SIGNED_BYTES]).expect("122");
    let record = proof::record(signed, checked.entries, &tree, 0x2b810).expect("a record");
    let bytes = proof::open_record(&record).expect("a proof");
    assert!(keepcrypt_core::verify_bucket_proof(bytes).is_ok());
    assert_eq!((tree.largest_bucket(), record.len()), (17, 2048));
}

// The same body replayed over the command line's own process, with a Unix socket as systemd passes one.
#[test]
fn the_command_serves_a_socket_it_is_given() {
    use std::io::{Read, Write};
    use std::os::fd::OwnedFd;
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::process::{Command, Stdio};

    let site = Site::new();
    site.register(CODE, 0);
    site.signed("day1", TODAY);
    let pages = site.dir.join("pages");
    std::fs::create_dir(&pages).expect("made");
    std::fs::write(pages.join("dist-manifest.json"), "{\"files\":[]}").expect("written");
    let socket = site.dir.join("s");
    let listener = UnixListener::bind(&socket).expect("a socket");
    let run = |arguments: &[&str]| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_kcr-server"));
        command.args(arguments).current_dir(&site.dir.0);
        command
    };
    let key = kcr_core::to_hex(public().as_bytes());
    for bad in [
        &[][..],
        &["serve"],
        &[
            "serve",
            "--data",
            "data",
            "--key",
            &key,
            "--pages",
            "pages",
            "--listen",
            "0.0.0.0:0",
        ],
        &["init", "--data", "data", "--origin", "registry.test/log"],
        &["export", "--data", "nowhere", "out"],
        &["install", "--data", "data", "--key", "00", "day1"],
    ] {
        let output = run(bad).output().expect("it runs");
        assert!(
            !output.status.success() && output.stdout.is_empty(),
            "{bad:?}"
        );
    }
    let server = run(&[
        "serve", "--data", "data", "--key", &key, "--pages", "pages", "--listen", "stdin",
    ])
    .stdin(Stdio::from(OwnedFd::from(listener)))
    .stdout(Stdio::piped())
    .stderr(Stdio::piped())
    .spawn()
    .expect("it starts");
    let ask = |request: String| {
        let mut stream = UnixStream::connect(&socket).expect("connected");
        stream.write_all(request.as_bytes()).expect("sent");
        let mut answer = Vec::new();
        stream.read_to_end(&mut answer).expect("an answer");
        String::from_utf8_lossy(&answer).into_owned()
    };
    let get = |path: &str| {
        ask(format!(
            "GET {path} HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n"
        ))
    };
    assert!(get("/v1/proof/2b810").starts_with("HTTP/1.1 503 "));
    assert!(
        run(&["install", "--data", "data", "--key", &key, "day1"])
            .status()
            .expect("it runs")
            .success()
    );
    let pid = server.id().to_string();
    assert!(
        Command::new("kill")
            .args(["-HUP", &pid])
            .status()
            .expect("sent")
            .success()
    );
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while !get("/v1/proof/2b810").starts_with("HTTP/1.1 200 ") {
        assert!(
            std::time::Instant::now() < deadline,
            "the reload never came"
        );
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let today = kcr_server::now().expect("a clock").0.get();
    let request = body(&code(9), today, 0);
    let answer = ask(format!(
        "POST /v1/register HTTP/1.1\r\nHost: x\r\nConnection: close\r\nContent-Type: application/json\r\nUser-Agent: seen\r\nCookie: a=b\r\nContent-Length: {}\r\n\r\n{request}",
        request.len()
    ));
    assert!(
        answer.starts_with("HTTP/1.1 200 ") && answer.ends_with("{\"count\":1}"),
        "{answer}"
    );
    assert!(
        Command::new("kill")
            .args(["-TERM", &pid])
            .status()
            .expect("sent")
            .success()
    );
    let output = server.wait_with_output().expect("it stops");
    assert!(output.status.success());
    assert!(output.stdout.is_empty() && output.stderr.is_empty());
}
