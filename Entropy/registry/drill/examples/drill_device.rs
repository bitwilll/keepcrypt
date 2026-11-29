//! The device's part of the duplicate-seed drill (registry/drill/drill.mjs): keepcrypt-core's own session, built
//! with the test registry key, over stdin and stdout. Every seed is a public vector's (vectors/kcr.json); no word
//! is printed, only how many a verified go-ahead revealed.
//!
//!   drill_device ROLLS     ROLLS are the dice digits of a 12-word dice-only ceremony
//!
//! It prints "minimum N", "check URL" and then reads commands, one a line, and answers each with one line:
//!   code TEXT | qr TEXT | snapshot PATH   "revealed N words", "collision report URL" or "refused"
//!   match                                 "collision report URL": the user taps Match found
//! After a reveal it prints "register URL", after a collision the next ceremony's "minimum N", and ends.

use std::io::{BufRead, Write};
use std::process::ExitCode;

use keepcrypt_core::{
    Checking, Discard, GoAhead, Mode, Platform, Rejected, SeedLength, Session, Wiped,
    registry_key_is_test, self_test, verify_bucket_proof_qr, verify_snapshot,
};

fn say(line: &str) -> Result<(), &'static str> {
    let mut out = std::io::stdout();
    writeln!(out, "{line}").map_err(|_| "stdout")?;
    out.flush().map_err(|_| "stdout")
}

/// The sealed session of a dice-only ceremony over `rolls`, taken into its check.
fn checking(rolls: &str) -> Result<Session<Checking>, &'static str> {
    let session =
        Session::new(SeedLength::Words12, Mode::DiceOnly, Platform::Pi).map_err(|_| "a session")?;
    let mut session = session.commit().map_err(|_| "commit")?.start_dice();
    say(&format!("minimum {}", session.minimum_rolls()))?;
    for digit in rolls.bytes() {
        session = session
            .push_roll(digit.wrapping_sub(b'0'))
            .map_err(|_| "a roll")?;
    }
    let sealed = session.finish().map_err(|_| "finish")?;
    sealed.start_check().map_err(|_| "start_check")
}

/// A collision: its report's URL, and the minimum of the ceremony that must follow.
fn stopped(wiped: &Wiped) -> Result<(), &'static str> {
    let Some(report) = wiped.collision_report() else {
        return Err("a collision report");
    };
    say(&format!("collision report {}", report.url()))?;
    let next = wiped
        .restart(SeedLength::Words12, Mode::DiceOnly)
        .map_err(|_| "restart")?;
    let next = next.commit().map_err(|_| "commit")?.start_dice();
    say(&format!("minimum {}", next.minimum_rolls()))
}

fn run() -> Result<(), &'static str> {
    if !registry_key_is_test() {
        return Err("the drill needs the test registry key");
    }
    self_test().map_err(|_| "self_test")?;
    let Some(rolls) = std::env::args().nth(1) else {
        return Err("ROLLS");
    };
    let mut session = checking(&rolls)?;
    say(&format!("check {}", session.check_request().url()))?;
    let mut input = std::io::stdin().lock();
    let mut line = String::new();
    loop {
        line.clear();
        if input.read_line(&mut line).map_err(|_| "stdin")? == 0 {
            return Ok(());
        }
        let (command, rest) = match line.trim_end().split_once(' ') {
            Some(parts) => parts,
            None => (line.trim_end(), ""),
        };
        let result = match command {
            "match" => return stopped(&session.discard(Discard::Collision)),
            "code" => session.reveal(GoAhead::Code(rest)),
            "qr" => match verify_bucket_proof_qr(rest) {
                Ok(proof) => session.reveal(GoAhead::BucketProof(&proof)),
                Err(_) => {
                    say("refused")?;
                    continue;
                }
            },
            "snapshot" => {
                let file = std::fs::read(rest).map_err(|_| "the snapshot file")?;
                match verify_snapshot(&file) {
                    Ok(snapshot) => session.reveal(GoAhead::Snapshot(&snapshot)),
                    Err(_) => {
                        say("refused")?;
                        continue;
                    }
                }
            }
            _ => return Err("a command"),
        };
        match result {
            Ok(open) => {
                say(&format!("revealed {} words", open.mnemonic().word_count()))?;
                let (_, registration) = open.registration().map_err(|_| "registration")?;
                return say(&format!("register {}", registration.url()));
            }
            Err(Rejected::Retry(again, _)) => {
                say("refused")?;
                session = again;
            }
            Err(Rejected::Collision(wiped)) => return stopped(&wiped),
        }
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(what) => {
            // A fixed word, never input.
            match say(&format!("failed {what}")) {
                Ok(()) => ExitCode::FAILURE,
                Err(_) => ExitCode::from(2),
            }
        }
    }
}
