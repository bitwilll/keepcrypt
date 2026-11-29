//! Registrations, refusals and headers, through the router.

use std::sync::atomic::Ordering;

use crate::common::{
    Answer, Dir, Site, TODAY, YESTERDAY, body, code, count, day, nonce, raw_body, tag,
};
use axum::body::{Body, Bytes};
use axum::http::{Request, StatusCode};
use http_body_util::{BodyExt, Empty};
use kcr_core::{SealCode, pow};
use kcr_server::pages::Pages;
use kcr_server::{Error, operate};
use sha2::{Digest, Sha256};

// The vector's code, so T is checked against the docs.
const CODE: &str = "JXP3RDXYACJZ1NAX3RGQDJCJJN";
const T: &str = "2b8103c8dd64611df5c8c28b8fbf864a1005372f5da06a5777f92708ce79cb5c";

#[test]
fn new_again_and_replay() {
    let site = Site::new();
    let first = body(CODE, TODAY, 0);
    assert_eq!(count(&site.post(first.clone())), "{\"count\":1}");
    assert_eq!(count(&site.post(first.clone())), "{\"count\":1}");
    assert_eq!(site.rows(), (1, 1, 1, 1));
    // Another proof of work for the same code, dated yesterday, is another registration.
    assert_eq!(count(&site.post(body(CODE, YESTERDAY, 0))), "{\"count\":2}");
    assert_eq!(count(&site.post(first)), "{\"count\":2}");
    assert_eq!(count(&site.register(&code(7), 0)), "{\"count\":1}");
    assert_eq!(site.rows(), (2, 3, 3, 3));
    let (stored, stored_day): (Vec<u8>, u32) = site
        .sql()
        .query_row("SELECT tag, first_day FROM tags WHERE count = 2", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .expect("the row");
    assert_eq!(
        (kcr_core::hex::<32>(T.as_bytes()).map(Vec::from), stored_day),
        (Some(stored), TODAY)
    );
}

// Every refusal: its status, no body, nothing stored, nothing of the request in the answer.
#[test]
fn refusals() {
    let site = Site::new();
    let good = nonce(CODE, TODAY, 0);
    let refused = |body: String, want: StatusCode| {
        let shown = body.clone();
        let answer = site.post(body);
        assert_eq!(answer.status, want, "{shown}");
        assert!(answer.body.is_empty(), "{shown}");
        let headers = format!("{:?}", answer.headers).to_uppercase();
        assert!(!headers.contains("JXP3R"), "{shown}");
    };
    let bad_codes = [
        CODE.to_ascii_lowercase(),
        "JXP3R-DXYAC-JZ1NA-X3RGQ-DJCJJN".to_owned(),
        CODE[..25].to_owned(),
        format!("{CODE}0"),
        CODE.replace('1', "I"),
        CODE.replace('1', "L"),
        CODE.replace('0', "O"),
        format!("{}U", &CODE[..25]),
        format!("{} ", &CODE[..25]),
        format!("{}\\u004e", &CODE[..25]),
        format!("{}\u{e9}", &CODE[..24]),
        String::new(),
    ];
    for bad in bad_codes.iter().filter(|bad| *bad != CODE) {
        refused(raw_body(bad, TODAY, good), StatusCode::BAD_REQUEST);
    }
    for (bad, want) in [
        (String::new(), 400),
        ("{}".to_owned(), 400),
        ("null".to_owned(), 400),
        (format!("[\"{CODE}\",{TODAY},\"{good:016x}\"] "), 400),
        (format!("{} {{}}", raw_body(CODE, TODAY, good)), 400),
        (format!("{{\"code\":\"{CODE}\",\"day\":{TODAY}}}"), 400),
        (raw_body(CODE, TODAY, good).replace("}", ",\"ip\":1}"), 400),
        (
            raw_body(CODE, TODAY, good).replace("\"day\"", "\"day\":1,\"day\""),
            400,
        ),
        (
            raw_body(CODE, TODAY, good).replace("\"day\":", "\"day\":\"x\",\"d\":"),
            400,
        ),
        (
            raw_body(CODE, TODAY, good).replace(&TODAY.to_string(), "-1"),
            400,
        ),
        (
            raw_body(CODE, TODAY, good).replace(&TODAY.to_string(), "4294967296"),
            400,
        ),
        (
            raw_body(CODE, TODAY, good).replace(&format!("{good:016x}"), "0"),
            400,
        ),
        (
            raw_body(CODE, TODAY, good).replace(&format!("{good:016x}"), "000000000000ABCD"),
            400,
        ),
        (
            raw_body(CODE, TODAY, good).replace(&format!("{good:016x}"), "00000000000000001"),
            400,
        ),
        (body(CODE, 20261127, 0), 403),
        (body(CODE, 20261130, 0), 403),
        (raw_body(CODE, 20261131, good), 403),
        (raw_body(CODE, 0, good), 403),
        (raw_body(CODE, YESTERDAY, good), 403),
        (raw_body(&code(1), TODAY, good), 403),
        (
            format!("{}{}", raw_body(CODE, TODAY, good), " ".repeat(200)),
            413,
        ),
        ("x".repeat(257), 413),
        ("x".repeat(100_000), 413),
    ] {
        refused(bad, StatusCode::from_u16(want).expect("a status"));
    }
    // The nonce just before a sufficient one is not sufficient.
    let code = SealCode::parse(CODE.as_bytes()).expect("a code");
    assert!(good > 0 && pow::check(day(TODAY), &code, (good - 1).to_be_bytes()).is_none());
    refused(raw_body(CODE, TODAY, good - 1), StatusCode::FORBIDDEN);
    assert_eq!(site.rows(), (0, 0, 0, 0));
    // A body of exactly 256 bytes is read.
    let longest = raw_body(CODE, TODAY, good);
    let padded = format!("{longest}{}", " ".repeat(256 - longest.len()));
    assert_eq!(count(&site.post(padded)), "{\"count\":1}");
}

#[test]
fn only_json_posts() {
    let site = Site::new();
    for media in [
        None,
        Some("text/plain"),
        Some("application/x-www-form-urlencoded"),
        Some("application/json; charset=utf-8"),
    ] {
        let mut request = Request::post("/v1/register");
        if let Some(media) = media {
            request = request.header("content-type", media);
        }
        let answer = site.send(
            request
                .body(Body::from(body(CODE, TODAY, 0)))
                .expect("a request"),
        );
        assert_eq!(answer.status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
    }
    for (method, path) in [
        ("GET", "/v1/register"),
        ("PUT", "/v1/register"),
        ("POST", "/v1/proof/2b810"),
        ("DELETE", "/log/checkpoint"),
    ] {
        let request = Request::builder()
            .method(method)
            .uri(path)
            .body(Body::empty());
        let answer = site.send(request.expect("a request"));
        assert_eq!(
            answer.status,
            StatusCode::METHOD_NOT_ALLOWED,
            "{method} {path}"
        );
        assert!(answer.body.is_empty());
    }
    assert_eq!(site.rows(), (0, 0, 0, 0));
}

#[test]
fn a_body_that_never_ends_times_out() {
    let stalled = Empty::<Bytes>::new().with_trailers(std::future::pending());
    let site = Site::new();
    let answer = site.post(Body::new(stalled));
    assert_eq!(answer.status, StatusCode::REQUEST_TIMEOUT);
}

#[test]
fn the_cap_is_global_and_by_the_minute() {
    let site = Site::with(2, None);
    // Refused registrations take nothing from it.
    for _ in 0..5 {
        assert_eq!(
            site.post(raw_body(CODE, TODAY, 0)).status,
            StatusCode::FORBIDDEN
        );
    }
    assert_eq!(count(&site.register(&code(1), 0)), "{\"count\":1}");
    assert_eq!(count(&site.register(&code(2), 0)), "{\"count\":1}");
    let third = body(&code(3), TODAY, 0);
    let answer = site.post(third.clone());
    assert_eq!(answer.status, StatusCode::TOO_MANY_REQUESTS);
    assert!(answer.body.is_empty());
    assert_eq!(site.rows(), (2, 2, 2, 2));
    site.minute.store(2, Ordering::Relaxed);
    assert_eq!(count(&site.post(third)), "{\"count\":1}");
}

// A count stops at 65,535: answered, and neither counted nor logged again.
#[test]
fn a_count_saturates() {
    let site = Site::new();
    assert_eq!(count(&site.register(CODE, 0)), "{\"count\":1}");
    site.sql()
        .execute("UPDATE tags SET count = 65534", [])
        .expect("set");
    let next = nonce(CODE, TODAY, 0) + 1;
    assert_eq!(count(&site.register(CODE, next)), "{\"count\":65535}");
    assert_eq!(site.rows().1, 2);
    let next = nonce(CODE, TODAY, next) + 1;
    assert_eq!(count(&site.register(CODE, next)), "{\"count\":65535}");
    assert_eq!(site.rows(), (1, 2, 3, 65_535));
}

// A new seal is refused where no snapshot or proof could hold it; a known one still counts.
#[test]
fn a_full_bucket_and_a_full_registry() {
    let site = Site::new();
    assert_eq!(count(&site.register(CODE, 0)), "{\"count\":1}");
    let mut db = site.sql();
    let fill = db.transaction().expect("a transaction");
    for n in 0..65_534u32 {
        let mut t = [0u8; 32];
        t[..3].copy_from_slice(&[0x2b, 0x81, 0x00]);
        t[4..8].copy_from_slice(&n.to_be_bytes());
        fill.execute("INSERT INTO tags VALUES (?1, 1, 20261129)", [t])
            .expect("a tag");
    }
    fill.commit().expect("committed");
    // A code whose tag is in the vector's bucket, 2b810.
    let same_bucket = (0..)
        .map(code)
        .find(|c| tag(c).bucket() == 0x2b810)
        .expect("one");
    let answer = site.register(&same_bucket, 0);
    assert_eq!(answer.status, StatusCode::SERVICE_UNAVAILABLE);
    let rows = site.rows();
    assert_eq!((rows.0, rows.1, rows.2), (65_535, 1, 1));
    assert_eq!(count(&site.register(&code(1), 0)), "{\"count\":1}");
    let next = nonce(CODE, TODAY, 0) + 1;
    assert_eq!(count(&site.register(CODE, next)), "{\"count\":2}");
    db.execute("UPDATE meta SET seals = 4194304", [])
        .expect("set");
    assert_eq!(
        site.register(&code(2), 0).status,
        StatusCode::SERVICE_UNAVAILABLE
    );
    assert_eq!(
        count(&site.register(CODE, nonce(CODE, TODAY, next) + 1)),
        "{\"count\":3}"
    );
}

// A registration is all or nothing: its last write (the log's) fails, and nothing of it is kept; the
// same request then works.
#[test]
fn a_failed_registration_leaves_nothing() {
    let site = Site::new();
    assert_eq!(count(&site.register(CODE, 0)), "{\"count\":1}");
    let db = site.sql();
    for (table, event) in [
        ("log", "INSERT"),
        ("tags", "INSERT"),
        ("tags", "UPDATE"),
        ("meta", "UPDATE"),
    ] {
        db.execute_batch(&format!(
            "CREATE TRIGGER fault BEFORE {event} ON {table} BEGIN SELECT RAISE(ABORT, 'x'); END"
        ))
        .expect("a trigger");
        let again = body(CODE, TODAY, nonce(CODE, TODAY, 0) + 1);
        let new = body(&code(5), TODAY, 0);
        for request in [again, new] {
            let answer = site.post(request);
            if answer.status != StatusCode::OK {
                assert_eq!(answer.status, StatusCode::INTERNAL_SERVER_ERROR);
                assert!(answer.body.is_empty());
            }
        }
        db.execute_batch("DROP TRIGGER fault").expect("dropped");
        let (tags, entries, replays, total) = site.rows();
        assert_eq!((entries, replays), (total, total), "{table} {event}");
        let seals: i64 = db
            .query_row("SELECT seals FROM meta", [], |r| r.get(0))
            .expect("seals");
        assert_eq!(seals, tags, "{table} {event}");
    }
    // Whatever was refused above is accepted now.
    assert_eq!(count(&site.register(&code(5), 0)), "{\"count\":1}");
    assert_eq!(
        count(&site.register(CODE, nonce(CODE, TODAY, 0) + 1)),
        "{\"count\":2}"
    );
    assert_eq!(site.rows(), (2, 3, 3, 3));
}

#[test]
fn replay_records_last_two_days() {
    let site = Site::new();
    let db = site.sql();
    for d in [20261126, 20261127, YESTERDAY, TODAY] {
        db.execute("INSERT INTO pow_seen VALUES (?1, zeroblob(16))", [d])
            .expect("a record");
    }
    assert_eq!(count(&site.register(CODE, 0)), "{\"count\":1}");
    let days: Vec<u32> = db
        .prepare("SELECT day FROM pow_seen ORDER BY day")
        .expect("a query")
        .query_map([], |r| r.get(0))
        .expect("rows")
        .map(|d| d.expect("a day"))
        .collect();
    assert_eq!(days, [YESTERDAY, TODAY, TODAY]);
}

fn check_headers(answer: &Answer) {
    for (name, want) in [
        (
            "content-security-policy",
            "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' data:; connect-src 'self'; manifest-src 'self'; worker-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'",
        ),
        ("x-content-type-options", "nosniff"),
        ("referrer-policy", "no-referrer"),
        ("cross-origin-opener-policy", "same-origin"),
        ("cross-origin-resource-policy", "same-origin"),
    ] {
        assert_eq!(answer.headers[name], want);
    }
    assert!(answer.headers.contains_key("permissions-policy"));
    assert!(answer.headers.contains_key("cache-control"));
    for never in [
        "set-cookie",
        "server",
        "access-control-allow-origin",
        "x-powered-by",
    ] {
        assert!(!answer.headers.contains_key(never), "{never}");
    }
}

#[test]
fn headers_on_every_answer_and_503_before_the_first_install() {
    let site = Site::new();
    for (path, want) in [
        ("/v1/proof/2b810", 503),
        ("/v1/snapshot/latest", 503),
        ("/log/checkpoint", 503),
        ("/log/tile/0/000", 503),
        ("/log/tile/entries/000", 503),
        ("/log/tile/0/0", 404),
        ("/log/tile/../checkpoint", 404),
        ("/v1/proof/2B810", 400),
        ("/v1/proof/2b81", 400),
        ("/v1/proof/2b8100", 400),
        ("/v1/proof/2b81g", 400),
        ("/v1/proof/%32b810", 503),
        ("/v1/proof/", 404),
        ("/v1/register", 405),
        ("/v1/nothing", 404),
        ("/", 404),
        ("/JXP3RDXYACJZ1NAX3RGQDJCJJN", 404),
    ] {
        let answer = site.get(path);
        assert_eq!(answer.status.as_u16(), want, "{path}");
        assert!(answer.body.is_empty(), "{path}");
        check_headers(&answer);
    }
    check_headers(&site.register(CODE, 0));
    check_headers(&site.post("x"));
}

fn write_pages(dir: &Dir, files: &[(&str, &[&str], &str, &[u8])]) {
    let listed: Vec<serde_json::Value> = files
        .iter()
        .map(|(path, urls, media, data)| {
            std::fs::write(dir.join(path), data).expect("written");
            let digest: [u8; 32] = Sha256::digest(data).into();
            serde_json::json!({ "path": path, "urls": urls, "type": media, "bytes": data.len(),
                "sha256": kcr_core::to_hex(&digest) })
        })
        .collect();
    let manifest = serde_json::json!({ "files": listed }).to_string();
    std::fs::write(dir.join("dist-manifest.json"), manifest).expect("written");
}

#[test]
fn pages_are_the_manifest_s_and_nothing_else() {
    let dir = Dir::new();
    let html = "text/html; charset=utf-8";
    let js = "text/javascript; charset=utf-8";
    write_pages(
        &dir,
        &[
            (
                "index.html",
                &["/", "/check", "/register"],
                html,
                b"<p>page",
            ),
            ("app-00.js", &["/app-00.js"], js, b"1"),
        ],
    );
    std::fs::write(dir.join("secret.txt"), "not listed").expect("written");
    let site = Site::with(1, Some(&dir.0));
    for path in ["/", "/check", "/register", "/check?x=1"] {
        let answer = site.get(path);
        assert_eq!(
            (answer.status, &answer.body[..]),
            (StatusCode::OK, &b"<p>page"[..]),
            "{path}"
        );
        assert_eq!(answer.headers["content-type"], html);
        check_headers(&answer);
    }
    assert_eq!(site.get("/app-00.js").headers["content-type"], js);
    let head = Request::head("/check")
        .body(Body::empty())
        .expect("a request");
    let head = site.send(head);
    assert_eq!((head.status, head.body.len()), (StatusCode::OK, 0));
    assert_eq!(head.headers["content-length"], "7");
    for path in [
        "/secret.txt",
        "/dist-manifest.json",
        "/index.html",
        "/check/",
        "//",
        "/../data/registry.db",
        "/%2e%2e/secret.txt",
        "/..%2fsecret.txt",
        "/./app-00.js",
        "/app-00.js/",
        "/APP-00.js",
        "/app-00.js%00",
        "/app-00%2ejs",
    ] {
        assert_eq!(site.get(path).status, StatusCode::NOT_FOUND, "{path}");
    }
    let post = Request::post("/check")
        .body(Body::empty())
        .expect("a request");
    assert_eq!(site.send(post).status, StatusCode::METHOD_NOT_ALLOWED);
}

#[test]
fn a_page_build_that_does_not_match_is_refused() {
    let html = "text/html; charset=utf-8";
    let read = |dir: &Dir| Pages::read(&dir.0).map(|_| ());
    let dir = Dir::new();
    assert_eq!(read(&dir), Err(Error::Read));
    let good: &[(&str, &[&str], &str, &[u8])] = &[("a.html", &["/"], html, b"a")];
    write_pages(&dir, good);
    assert_eq!(read(&dir), Ok(()));
    std::fs::write(dir.join("a.html"), "b").expect("written");
    assert_eq!(read(&dir), Err(Error::Pages));
    std::fs::remove_file(dir.join("a.html")).expect("removed");
    assert_eq!(read(&dir), Err(Error::Read));
    std::fs::write(dir.join("real"), "a").expect("written");
    std::os::unix::fs::symlink(dir.join("real"), dir.join("a.html")).expect("a link");
    assert_eq!(read(&dir), Err(Error::Pages));
    std::fs::remove_file(dir.join("a.html")).expect("removed");
    for bad in [
        &[("a.html", &["/", "/"][..], html, &b"a"[..])][..],
        &[("a.html", &["a"], html, b"a")],
        &[("a.html", &["/v1"], html, b"a")],
        &[("a.html", &["/log"], html, b"a")],
        &[("a.html", &["/x/y"], html, b"a")],
        &[("a.html", &["/.x"], html, b"a")],
        &[("a.html", &["/"], "text/plain", b"a")],
    ] {
        write_pages(&dir, bad);
        assert_eq!(read(&dir), Err(Error::Pages), "{bad:?}");
    }
    write_pages(&dir, good);
    let manifest = std::fs::read_to_string(dir.join("dist-manifest.json")).expect("read");
    for bad in [
        manifest.replace("a.html", "../a.html"),
        manifest.replace("a.html", "/etc/hosts"),
        manifest.replace("a.html", ".a"),
        manifest.replace("\"files\"", "\"more\":[],\"files\""),
        manifest.replace("\"bytes\":1", "\"bytes\":2"),
        manifest.replace("\"path\"", "\"extra\":1,\"path\""),
    ] {
        std::fs::write(dir.join("dist-manifest.json"), bad).expect("written");
        assert_eq!(read(&dir), Err(Error::Pages));
    }
}

// registry/web's real build, where there is one (its dist is not in the repository).
#[test]
fn the_web_build_is_read() {
    let dist = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../web/dist");
    if !dist.join("dist-manifest.json").exists() {
        return;
    }
    let site = Site::with(1, Some(&dist));
    for path in ["/", "/check", "/register", "/sw.js", "/app.webmanifest"] {
        assert_eq!(site.get(path).status, StatusCode::OK, "{path}");
    }
}

#[test]
fn init_never_replaces_a_registry() {
    let site = Site::new();
    assert_eq!(
        operate::init(&site.data(), &crate::common::origin()),
        Err(Error::Write)
    );
    std::fs::remove_dir(site.data().join("installed")).expect("removed");
    assert_eq!(
        operate::init(&site.data(), &crate::common::origin()),
        Err(Error::Write)
    );
}
