//! kcr-signer, for an offline computer:
//!
//!   kcr-signer public --key KEY.pem
//!   kcr-signer sign --key KEY.pem --origin HOST/log --in DIR --out DIR
//!                   (--first | --last-snapshot FILE.kcr --last-checkpoint FILE [--last-key HEX])
//!   kcr-signer rotate --key OLD.pem --new HEX --day YYYYMMDD --out FILE
//!
//! --last-key is the key the last files were signed with, when it was not this one (after a rotation).
#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::path::Path;

use kcr_core::note::Origin;
use kcr_core::{Day, public_key_from_hex, to_hex};
use kcr_signer::{Error, Last, read_key, rotate, sign};

fn main() -> Result<(), Error> {
    run(std::env::args().skip(1).collect())
}

/// The options after the command, each once and with its value (`--first` has none).
struct Options(BTreeMap<String, String>);

impl Options {
    fn parse(arguments: &[String], allowed: &[&str]) -> Result<Self, Error> {
        let mut found = BTreeMap::new();
        let mut rest = arguments.iter();
        while let Some(name) = rest.next() {
            if !allowed.contains(&name.as_str()) {
                return Err(Error::Usage);
            }
            let value = if name == "--first" {
                String::new()
            } else {
                rest.next().ok_or(Error::Usage)?.clone()
            };
            if found.insert(name.clone(), value).is_some() {
                return Err(Error::Usage);
            }
        }
        Ok(Self(found))
    }

    fn get(&self, name: &str) -> Result<&str, Error> {
        match self.0.get(name) {
            Some(value) => Ok(value),
            None => Err(Error::Usage),
        }
    }

    fn path(&self, name: &str) -> Result<&Path, Error> {
        Ok(Path::new(self.get(name)?))
    }

    fn has(&self, name: &str) -> bool {
        self.0.contains_key(name)
    }
}

fn run(arguments: Vec<String>) -> Result<(), Error> {
    let (command, rest) = arguments.split_first().ok_or(Error::Usage)?;
    match command.as_str() {
        "public" => {
            let options = Options::parse(rest, &["--key"])?;
            print_public(&to_hex(
                read_key(options.path("--key")?)?.verifying_key().as_bytes(),
            ));
            Ok(())
        }
        "sign" => {
            let options = Options::parse(
                rest,
                &[
                    "--key",
                    "--origin",
                    "--in",
                    "--out",
                    "--first",
                    "--last-snapshot",
                    "--last-checkpoint",
                    "--last-key",
                ],
            )?;
            let origin = Origin::new(options.get("--origin")?).map_err(|_| Error::Usage)?;
            let last_given = ["--last-snapshot", "--last-checkpoint", "--last-key"]
                .iter()
                .any(|name| options.has(name));
            if options.has("--first") && last_given {
                return Err(Error::Usage);
            }
            let key = read_key(options.path("--key")?)?;
            let last = if options.has("--first") {
                None
            } else {
                let last_key = if options.has("--last-key") {
                    public_key_from_hex(options.get("--last-key")?).map_err(|_| Error::Usage)?
                } else {
                    key.verifying_key()
                };
                Some(Last {
                    snapshot: options.path("--last-snapshot")?,
                    checkpoint: options.path("--last-checkpoint")?,
                    key: last_key,
                })
            };
            sign(
                &key,
                &origin,
                options.path("--in")?,
                options.path("--out")?,
                last,
            )
        }
        "rotate" => {
            let options = Options::parse(rest, &["--key", "--new", "--day", "--out"])?;
            let new = public_key_from_hex(options.get("--new")?).map_err(Error::Rotation)?;
            let day = options
                .get("--day")?
                .parse::<u32>()
                .map_err(|_| Error::Usage)?;
            let day = Day::new(day).map_err(Error::Rotation)?;
            let key = read_key(options.path("--key")?)?;
            rotate(&key, &new, day, options.path("--out")?)
        }
        _ => Err(Error::Usage),
    }
}

#[expect(
    clippy::print_stdout,
    reason = "the public key is this command's answer"
)]
fn print_public(key: &str) {
    println!("{key}");
}
