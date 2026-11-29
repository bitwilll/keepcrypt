//! registry/web's built files, read once at the start: exactly those its dist-manifest.json lists, at
//! exactly the URL paths it lists, each with its size and SHA-256. A request is a lookup in that list;
//! no request path ever reaches the file system.

use std::collections::BTreeMap;
use std::path::Path;

use axum::body::Bytes;
use kcr_core::to_hex;
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::Error;
use crate::operate::read;

const MAX_MANIFEST: usize = 64 * 1024;
const MAX_FILE: usize = 4 * 1024 * 1024;
/// The media types the page build writes.
const TYPES: [&str; 5] = [
    "text/html; charset=utf-8",
    "text/javascript; charset=utf-8",
    "text/css; charset=utf-8",
    "image/svg+xml",
    "application/manifest+json",
];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    files: Vec<Listed>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Listed {
    path: String,
    urls: Vec<String>,
    #[serde(rename = "type")]
    media: String,
    bytes: usize,
    sha256: String,
}

/// The files, by URL path.
#[derive(Default)]
pub struct Pages(BTreeMap<String, (&'static str, Bytes)>);

impl Pages {
    /// Reads a build. Anything that does not match its manifest is an error.
    pub fn read(dir: &Path) -> Result<Self, Error> {
        let manifest = read(&dir.join("dist-manifest.json"), MAX_MANIFEST)?;
        let manifest: Manifest = serde_json::from_slice(&manifest).map_err(|_| Error::Pages)?;
        let mut pages = BTreeMap::new();
        for listed in manifest.files {
            if !is_plain(&listed.path) {
                return Err(Error::Pages);
            }
            let media = TYPES
                .into_iter()
                .find(|media| *media == listed.media)
                .ok_or(Error::Pages)?;
            let path = dir.join(&listed.path);
            let meta = path.symlink_metadata().map_err(|_| Error::Read)?;
            if !meta.file_type().is_file() {
                return Err(Error::Pages);
            }
            let data = read(&path, MAX_FILE)?;
            let digest: [u8; 32] = Sha256::digest(&data).into();
            if data.len() != listed.bytes || to_hex(&digest) != listed.sha256 {
                return Err(Error::Pages);
            }
            let data = Bytes::from(data);
            for url in listed.urls {
                let plain = match url.strip_prefix('/') {
                    Some(name) => name.is_empty() || is_plain(name),
                    None => false,
                };
                if !plain || pages.insert(url, (media, data.clone())).is_some() {
                    return Err(Error::Pages);
                }
            }
        }
        Ok(Self(pages))
    }

    /// A file's media type and bytes.
    pub fn get(&self, path: &str) -> Option<(&'static str, Bytes)> {
        let (media, data) = self.0.get(path)?;
        Some((media, data.clone()))
    }
}

/// One name of letters, digits, dots, dashes and underscores, not starting with a dot, and not the
/// API's own first segment.
fn is_plain(name: &str) -> bool {
    let allowed = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_');
    !name.is_empty()
        && !name.starts_with('.')
        && name.bytes().all(allowed)
        && name != "v1"
        && name != "log"
}
