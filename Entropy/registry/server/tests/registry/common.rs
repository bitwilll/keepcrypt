//! A registry in a fresh temporary directory, driven through its router: no network. The test registry
//! seed signs, as the operator's signer would.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::response::Response;
use ed25519_dalek::{SigningKey, VerifyingKey};
use http_body_util::BodyExt;
use kcr_core::note::Origin;
use kcr_core::{Day, SealCode, Tag, pow};
use kcr_server::api::{Registry, router};
use kcr_server::pages::Pages;
use kcr_server::{Error, operate};
use sha2::{Digest, Sha256};
use tower::ServiceExt;

pub const TODAY: u32 = 20261129;
pub const YESTERDAY: u32 = 20261128;

pub fn day(value: u32) -> Day {
    Day::new(value).expect("a date")
}

pub fn origin() -> Origin {
    Origin::new("registry.test/log").expect("an origin")
}

pub fn key_of(label: &str) -> SigningKey {
    SigningKey::from_bytes(&Sha256::digest(label.as_bytes()).into())
}

pub fn test_key() -> SigningKey {
    key_of("KCE/test/registry-key/v1")
}

pub fn public() -> VerifyingKey {
    test_key().verifying_key()
}

/// A fresh directory, removed at the end.
pub struct Dir(pub PathBuf);

impl Dir {
    pub fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("kcr-server-{}-{n}", std::process::id()));
        std::fs::create_dir(&path).expect("a fresh directory");
        Self(path)
    }

    pub fn join(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).expect("removed");
    }
}

pub struct Site {
    pub dir: Dir,
    pub registry: Arc<Registry>,
    pub minute: Arc<AtomicU64>,
    runtime: tokio::runtime::Runtime,
}

pub struct Answer {
    pub status: StatusCode,
    pub headers: axum::http::HeaderMap,
    pub body: Vec<u8>,
}

impl Site {
    pub fn new() -> Self {
        Self::with(1_000_000, None)
    }

    pub fn with(per_minute: u32, pages: Option<&Path>) -> Self {
        let dir = Dir::new();
        let data = dir.join("data");
        std::fs::create_dir(&data).expect("a data directory");
        operate::init(&data, &origin()).expect("a new registry");
        let minute = Arc::new(AtomicU64::new(1));
        let clock = Arc::clone(&minute);
        let pages = match pages {
            Some(path) => Pages::read(path).expect("pages"),
            None => Pages::default(),
        };
        let registry = Registry::open(
            data,
            public(),
            pages,
            per_minute,
            Box::new(move || Ok((day(TODAY), clock.load(Ordering::Relaxed)))),
        )
        .expect("it opens");
        Self {
            dir,
            registry: Arc::new(registry),
            minute,
            runtime: tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("a runtime"),
        }
    }

    pub fn data(&self) -> PathBuf {
        self.dir.join("data")
    }

    pub fn send(&self, request: Request<Body>) -> Answer {
        let routes = router(Arc::clone(&self.registry));
        self.runtime.block_on(async move {
            let response: Response = routes.oneshot(request).await.expect("infallible");
            let (parts, body) = response.into_parts();
            let body = body.collect().await.expect("a body").to_bytes().to_vec();
            Answer {
                status: parts.status,
                headers: parts.headers,
                body,
            }
        })
    }

    pub fn get(&self, path: &str) -> Answer {
        self.send(Request::get(path).body(Body::empty()).expect("a request"))
    }

    pub fn post(&self, body: impl Into<Body>) -> Answer {
        let request = Request::post("/v1/register")
            .header("content-type", "application/json")
            .body(body.into());
        self.send(request.expect("a request"))
    }

    /// A registration with a proof of work found from `start` on.
    pub fn register(&self, code: &str, start: u64) -> Answer {
        self.post(body(code, TODAY, start))
    }

    pub fn export(&self, out: &str, on: u32) -> Result<(), Error> {
        operate::export(&self.data(), &self.dir.join(out), day(on))
    }

    /// Exports, signs with the test key and returns the signed directory.
    pub fn signed(&self, name: &str, on: u32) -> PathBuf {
        self.export(&format!("{name}-export"), on)
            .expect("an export");
        let out = self.dir.join(name);
        let input = self.dir.join(&format!("{name}-export"));
        kcr_signer::sign(&test_key(), &origin(), &input, &out, None).expect("signed");
        out
    }

    pub fn install(&self, dir: &Path) -> Result<(), Error> {
        operate::install(&self.data(), dir, &public())
    }

    pub fn sql(&self) -> rusqlite::Connection {
        rusqlite::Connection::open(operate::database(&self.data())).expect("the database")
    }

    /// Tags, log entries, replay records and all counts.
    pub fn rows(&self) -> (i64, i64, i64, i64) {
        let count = "SELECT (SELECT count(*) FROM tags), (SELECT count(*) FROM log),
             (SELECT count(*) FROM pow_seen), (SELECT coalesce(sum(count), 0) FROM tags)";
        self.sql()
            .query_row(count, [], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
            })
            .expect("counts")
    }
}

/// A made-up canonical code.
pub fn code(n: u32) -> String {
    const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
    (0..26u32)
        .map(|i| char::from(ALPHABET[(n.rotate_left(5 * i) as usize) % 32]))
        .collect()
}

pub fn tag(code: &str) -> Tag {
    SealCode::parse(code.as_bytes()).expect("a code").tag()
}

/// A nonce at or after `start`.
pub fn nonce(code: &str, on: u32, start: u64) -> u64 {
    let code = SealCode::parse(code.as_bytes()).expect("a code");
    let found = (start..).find(|n| pow::check(day(on), &code, n.to_be_bytes()).is_some());
    found.expect("a nonce")
}

pub fn raw_body(code: &str, on: u32, nonce: u64) -> String {
    format!("{{\"code\":\"{code}\",\"day\":{on},\"nonce\":\"{nonce:016x}\"}}")
}

pub fn body(code: &str, on: u32, start: u64) -> String {
    raw_body(code, on, nonce(code, on, start))
}

pub fn count(answer: &Answer) -> String {
    assert_eq!(answer.status, StatusCode::OK);
    String::from_utf8(answer.body.clone()).expect("text")
}
