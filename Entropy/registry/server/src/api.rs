//! The HTTP interface (registry/README.md, "Formats"). Every refusal is a status and an empty body:
//! nothing of a request is ever echoed, logged or stored, but T, its day and the replay record.

use std::future::poll_fn;
use std::path::PathBuf;
use std::pin::pin;
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

use axum::Router;
use axum::body::{Body, Bytes, HttpBody};
use axum::extract::{Path, Request, State};
use axum::http::header::{CACHE_CONTROL, CONTENT_DISPOSITION, CONTENT_TYPE, HeaderName};
use axum::http::{HeaderValue, Method, StatusCode, Uri};
use axum::middleware::map_response;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use ed25519_dalek::VerifyingKey;
use kcr_core::log::{Tile, bundle, leaf};
use kcr_core::{Day, SealCode, Tag, pow};
use serde::Deserialize;
use sha2::digest::zeroize::Zeroizing;

use crate::db::{Db, Registered};
use crate::installed::Installed;
use crate::pages::Pages;
use crate::{Error, operate};

/// The longest registration body.
const MAX_BODY: usize = 256;
/// How long a registration's body may take to arrive.
const BODY_TIME: Duration = Duration::from_secs(10);
/// Registrations a minute, over everyone.
pub const PER_MINUTE: u32 = 120;

const OCTETS: &str = "application/octet-stream";
const SHARED: &str = "public, max-age=3600";
const FOREVER: &str = "public, max-age=31536000, immutable";
const REVALIDATE: &str = "no-cache";

/// On every answer, the refusals included.
const HEADERS: [(&str, &str); 6] = [
    (
        "content-security-policy",
        "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' data:; \
         connect-src 'self'; manifest-src 'self'; worker-src 'self'; base-uri 'none'; \
         form-action 'none'; frame-ancestors 'none'",
    ),
    ("x-content-type-options", "nosniff"),
    ("referrer-policy", "no-referrer"),
    (
        "permissions-policy",
        "camera=(), microphone=(), geolocation=(), payment=(), usb=(), bluetooth=(), serial=(), \
         hid=(), midi=(), clipboard-read=(), display-capture=(), accelerometer=(), gyroscope=(), \
         magnetometer=(), browsing-topics=()",
    ),
    ("cross-origin-opener-policy", "same-origin"),
    ("cross-origin-resource-policy", "same-origin"),
];

/// Today and the running minute.
pub type Clock = Box<dyn Fn() -> Result<(Day, u64), Error> + Send + Sync>;

/// The registry a server runs.
pub struct Registry {
    db: Mutex<Db>,
    installed: RwLock<Option<Arc<Installed>>>,
    pages: Pages,
    cap: Mutex<Cap>,
    clock: Clock,
    data: PathBuf,
    key: VerifyingKey,
}

/// The global cap: registrations counted in the running minute.
struct Cap {
    minute: u64,
    used: u32,
    limit: u32,
}

impl Cap {
    fn take(&mut self, minute: u64) -> bool {
        if self.minute != minute {
            self.minute = minute;
            self.used = 0;
        }
        if self.used >= self.limit {
            return false;
        }
        self.used += 1;
        true
    }
}

impl Registry {
    /// Opens a data directory. What is installed there is verified first; if it does not verify,
    /// there is no registry to serve.
    pub fn open(
        data: PathBuf,
        key: VerifyingKey,
        pages: Pages,
        per_minute: u32,
        clock: Clock,
    ) -> Result<Self, Error> {
        Ok(Self {
            db: Mutex::new(Db::open(&operate::database(&data))?),
            installed: RwLock::new(operate::load(&data, &key)?.map(Arc::new)),
            pages,
            cap: Mutex::new(Cap {
                minute: 0,
                used: 0,
                limit: per_minute,
            }),
            clock,
            data,
            key,
        })
    }

    /// Serves what is installed now. If it does not verify, nothing is served (503) until a reload
    /// that does.
    pub fn reload(&self) -> Result<(), Error> {
        let next = operate::load(&self.data, &self.key);
        let Ok(mut installed) = self.installed.write() else {
            return Err(Error::Database);
        };
        match next {
            Ok(next) => {
                *installed = next.map(Arc::new);
                Ok(())
            }
            Err(error) => {
                *installed = None;
                Err(error)
            }
        }
    }

    fn installed(&self) -> Result<Arc<Installed>, StatusCode> {
        let Ok(installed) = self.installed.read() else {
            return Err(StatusCode::INTERNAL_SERVER_ERROR);
        };
        match &*installed {
            Some(installed) => Ok(Arc::clone(installed)),
            None => Err(StatusCode::SERVICE_UNAVAILABLE),
        }
    }
}

/// The routes. Pages are the fallback: a lookup by exact path.
pub fn router(registry: Arc<Registry>) -> Router {
    Router::new()
        .route("/v1/register", post(register))
        .route("/v1/proof/{prefix}", get(bucket_proof))
        .route("/v1/snapshot/latest", get(latest))
        .route("/log/checkpoint", get(checkpoint))
        .route("/log/tile/{*tile}", get(log_tile))
        .fallback(page)
        .layer(map_response(with_headers))
        .with_state(registry)
}

async fn with_headers(mut response: Response) -> Response {
    let headers = response.headers_mut();
    for (name, value) in HEADERS {
        headers.insert(
            HeaderName::from_static(name),
            HeaderValue::from_static(value),
        );
    }
    if !headers.contains_key(CACHE_CONTROL) {
        headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    }
    response
}

/// A body with its type and its caching.
fn answer(media: &'static str, caching: &'static str, body: impl Into<Body>) -> Response {
    let headers = [(CONTENT_TYPE, media), (CACHE_CONTROL, caching)];
    (headers, body.into()).into_response()
}

/// Runs `work` on a thread that may block.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, StatusCode> + Send + 'static,
) -> Result<T, StatusCode> {
    match tokio::task::spawn_blocking(work).await {
        Ok(result) => result,
        Err(_) => Err(StatusCode::INTERNAL_SERVER_ERROR),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Registration<'a> {
    code: &'a str,
    day: u32,
    nonce: &'a str,
}

async fn register(
    State(registry): State<Arc<Registry>>,
    request: Request,
) -> Result<Response, StatusCode> {
    let is_json = match request.headers().get(CONTENT_TYPE) {
        Some(value) => value.as_bytes().eq_ignore_ascii_case(b"application/json"),
        None => false,
    };
    if !is_json {
        return Err(StatusCode::UNSUPPORTED_MEDIA_TYPE);
    }
    let (today, minute) = (registry.clock)().map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let (tag, work, work_day) = {
        let mut buffer = Zeroizing::new([0u8; MAX_BODY]);
        let read = read_body(request.into_body(), &mut buffer);
        let length = match tokio::time::timeout(BODY_TIME, read).await {
            Ok(length) => length?,
            Err(_) => return Err(StatusCode::REQUEST_TIMEOUT),
        };
        prove(&buffer[..length], today)?
    };
    {
        let Ok(mut cap) = registry.cap.lock() else {
            return Err(StatusCode::INTERNAL_SERVER_ERROR);
        };
        if !cap.take(minute) {
            return Err(StatusCode::TOO_MANY_REQUESTS);
        }
    }
    let registered = blocking(move || {
        let Ok(mut db) = registry.db.lock() else {
            return Err(StatusCode::INTERNAL_SERVER_ERROR);
        };
        db.register(&tag, &work, work_day, today)
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
    })
    .await?;
    match registered {
        Registered::Count(count) => Ok(answer(
            "application/json",
            "no-store",
            format!("{{\"count\":{count}}}"),
        )),
        Registered::Full => Err(StatusCode::SERVICE_UNAVAILABLE),
    }
}

/// The tag, the replay record and its day of a registration body, if its proof of work is good. The
/// code is gone when this returns.
fn prove(body: &[u8], today: Day) -> Result<(Tag, [u8; 16], Day), StatusCode> {
    // serde would also read a list of the three values.
    if !body.trim_ascii_start().starts_with(b"{") {
        return Err(StatusCode::BAD_REQUEST);
    }
    let Ok(asked) = serde_json::from_slice::<Registration<'_>>(body) else {
        return Err(StatusCode::BAD_REQUEST);
    };
    let Ok(code) = SealCode::parse(asked.code.as_bytes()) else {
        return Err(StatusCode::BAD_REQUEST);
    };
    let Some(nonce) = kcr_core::hex::<8>(asked.nonce.as_bytes()) else {
        return Err(StatusCode::BAD_REQUEST);
    };
    let Ok(yesterday) = today.previous() else {
        return Err(StatusCode::INTERNAL_SERVER_ERROR);
    };
    let day = match Day::new(asked.day) {
        Ok(day) if day == today || day == yesterday => day,
        _ => return Err(StatusCode::FORBIDDEN),
    };
    match pow::check(day, &code, nonce) {
        Some(work) => Ok((code.tag(), work, day)),
        None => Err(StatusCode::FORBIDDEN),
    }
}

/// Reads a body into the fixed buffer; a longer one is refused.
async fn read_body(body: Body, buffer: &mut [u8; MAX_BODY]) -> Result<usize, StatusCode> {
    let mut body = pin!(body);
    let mut length = 0;
    while let Some(frame) = poll_fn(|context| body.as_mut().poll_frame(context)).await {
        let Ok(frame) = frame else {
            return Err(StatusCode::BAD_REQUEST);
        };
        let Some(data) = frame.data_ref() else {
            continue;
        };
        let Some(room) = buffer.get_mut(length..length + data.len()) else {
            return Err(StatusCode::PAYLOAD_TOO_LARGE);
        };
        room.copy_from_slice(data);
        length += data.len();
    }
    Ok(length)
}

async fn bucket_proof(
    State(registry): State<Arc<Registry>>,
    Path(prefix): Path<String>,
) -> Result<Response, StatusCode> {
    // Five digits are the bucket's 20 bits; a zero before them makes whole bytes.
    let Some([a, b, c]) = kcr_core::hex::<3>(format!("0{prefix}").as_bytes()) else {
        return Err(StatusCode::BAD_REQUEST);
    };
    let record = registry
        .installed()?
        .record(u32::from_be_bytes([0, a, b, c]))
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(answer(OCTETS, SHARED, record))
}

async fn latest(State(registry): State<Arc<Registry>>) -> Result<Response, StatusCode> {
    let installed = registry.installed()?;
    let name = format!("attachment; filename=\"{}\"", installed.name());
    let Ok(name) = HeaderValue::from_str(&name) else {
        return Err(StatusCode::INTERNAL_SERVER_ERROR);
    };
    let mut response = answer(OCTETS, REVALIDATE, installed.file());
    response.headers_mut().insert(CONTENT_DISPOSITION, name);
    Ok(response)
}

async fn checkpoint(State(registry): State<Arc<Registry>>) -> Result<Response, StatusCode> {
    let note = registry.installed()?.note();
    Ok(answer("text/plain; charset=utf-8", REVALIDATE, note))
}

/// A tile or an entry bundle of the log, up to the installed checkpoint's size.
async fn log_tile(
    State(registry): State<Arc<Registry>>,
    Path(path): Path<String>,
) -> Result<Response, StatusCode> {
    let tile = Tile::parse(&path).ok_or(StatusCode::NOT_FOUND)?;
    let installed = registry.installed()?;
    let bytes = match tile.level {
        Some(level) if level > 0 => installed.upper_tile(&tile).ok_or(StatusCode::NOT_FOUND)?,
        level => {
            let range = match tile.range() {
                Some(range) if range.end <= installed.head().size => range,
                _ => return Err(StatusCode::NOT_FOUND),
            };
            let entries = blocking(move || {
                let Ok(db) = registry.db.lock() else {
                    return Err(StatusCode::INTERNAL_SERVER_ERROR);
                };
                match db.log_entries(range) {
                    Ok(Some(entries)) => Ok(entries),
                    _ => Err(StatusCode::INTERNAL_SERVER_ERROR),
                }
            })
            .await?;
            match level {
                Some(_) => entries
                    .iter()
                    .flat_map(|(tag, day)| leaf(tag, *day))
                    .collect(),
                None => bundle(&entries),
            }
        }
    };
    Ok(answer(OCTETS, FOREVER, bytes))
}

async fn page(
    State(registry): State<Arc<Registry>>,
    method: Method,
    uri: Uri,
) -> Result<Response, StatusCode> {
    let (media, data): (_, Bytes) = registry
        .pages
        .get(uri.path())
        .ok_or(StatusCode::NOT_FOUND)?;
    match method {
        Method::GET => Ok(answer(media, REVALIDATE, data)),
        // The same headers, and the length a GET would give.
        Method::HEAD => {
            let mut response = answer(media, REVALIDATE, Body::empty());
            response.headers_mut().insert(
                axum::http::header::CONTENT_LENGTH,
                HeaderValue::from(data.len()),
            );
            Ok(response)
        }
        _ => Err(StatusCode::METHOD_NOT_ALLOWED),
    }
}
