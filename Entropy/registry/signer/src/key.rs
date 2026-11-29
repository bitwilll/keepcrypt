//! The signing key: exactly what `openssl genpkey -algorithm ed25519` writes, a PKCS#8 PEM of 48 DER
//! bytes (RFC 8410) on one base64 line. Every buffer that holds it is fixed and wiped.

use std::fs::File;
use std::io::Read;
use std::path::Path;

use base64ct::{Base64, Encoding};
use ed25519_dalek::SigningKey;
use sha2::digest::zeroize::Zeroizing;

use crate::Error;

const BEGIN: &[u8] = b"-----BEGIN PRIVATE KEY-----\n";
const END: &[u8] = b"\n-----END PRIVATE KEY-----\n";
const BASE64_CHARS: usize = 64;
/// The whole file.
const PEM_BYTES: usize = BEGIN.len() + BASE64_CHARS + END.len();
/// PrivateKeyInfo, version 0, algorithm 1.3.101.112, an octet string holding the 32-byte seed.
const DER_PREFIX: [u8; 16] = [
    0x30, 0x2e, 0x02, 0x01, 0x00, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x04, 0x22, 0x04, 0x20,
];

/// Reads the key file.
pub fn read(path: &Path) -> Result<SigningKey, Error> {
    let mut file = File::open(path).map_err(|_| Error::Read)?;
    // One byte more than a key, so a longer file is seen.
    let mut pem = Zeroizing::new([0u8; PEM_BYTES + 1]);
    let mut length = 0;
    while length < pem.len() {
        match file.read(&mut pem[length..]).map_err(|_| Error::Read)? {
            0 => break,
            n => length += n,
        }
    }
    parse(&pem[..length])
}

/// The key in a PEM file's bytes.
pub fn parse(pem: &[u8]) -> Result<SigningKey, Error> {
    let Some(text) = pem
        .strip_prefix(BEGIN)
        .and_then(|rest| rest.strip_suffix(END))
    else {
        return Err(Error::BadKeyFile);
    };
    if text.len() != BASE64_CHARS {
        return Err(Error::BadKeyFile);
    }
    let mut der = Zeroizing::new([0u8; 48]);
    match Base64::decode(text, &mut der[..]) {
        Ok(bytes) if bytes.len() == 48 => {}
        _ => return Err(Error::BadKeyFile),
    }
    let Some(seed) = der.strip_prefix(&DER_PREFIX) else {
        return Err(Error::BadKeyFile);
    };
    let mut fixed = Zeroizing::new([0u8; 32]);
    if seed.len() != fixed.len() {
        return Err(Error::BadKeyFile);
    }
    fixed.copy_from_slice(seed);
    Ok(SigningKey::from_bytes(&fixed))
}
