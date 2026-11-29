# KeepCrypt: rules for Claude Code

KeepCrypt-Entropy is an open-source Bitcoin seed generator built so the July 2026 Coldcard
weak-entropy theft cannot happen here. One Rust core (`core/`) does all randomness, seed and
backup work. Thin shells sit on top of it: Raspberry Pi firmware (`pi/`), an Android app, an
iPhone app (`mobile/`), plus a small public seal registry (`registry/`) and an offline Python
verifier (`tools/verify/`).

The specification lives in `docs/`. Read all of it before starting any milestone:

| File | Covers |
| --- | --- |
| `docs/design.md` | Why: incidents, threat model, entropy principles, mixing, health tests |
| `docs/build-plan.md` | What to build: architecture, repo layout, core API, CI rules, milestones M0 to M9 |
| `docs/pi-firmware.md` | Pi hardware, OS image, firmware, ceremony screens |
| `docs/mobile-apps.md` | Android and iPhone apps, capture protection, offline rules |
| `docs/seal-watchonly-braille.md` | Collision seal and registry, watch-only export, braille backup |
| `docs/release.md` | The owner's release procedure: tag, second build, offline signing, publishing |
| `docs/audit.md` | The external audit's packet: scope, threat-model review, findings, residuals, auditor questions |
| `docs/KeepCrypt-SeedBook_Braille.pdf` | The owner's braille reference: insert format and the full word list |

If the docs and this file disagree, stop and ask the owner. Do not guess.

## Workflow (mandatory on every task)

1. **Start of session:** read `tasks/lessons.md`, then the current milestone in `tasks/todo.md`.
2. **Plan first:** write or refine the plan in `tasks/todo.md` as `- [ ]` items, including a
   Verification list. **Check in with the owner before writing implementation code.**
3. **Track as you go:** tick items `- [x]` only after proving they work. Paste the proof under
   the milestone's Review section: test output, a simulator screenshot, a reproduced hash.
4. **Gates:** at the end of every milestone, stop, report against the gate in
   `docs/build-plan.md`, and wait for approval. Never start the next milestone on your own.
5. **Corrections:** after any correction from the owner, add an entry to `tasks/lessons.md`
   (Mistake, Root cause, Rule) before continuing.
6. **Bugs and failing CI:** fix them yourself, find the root cause, and never paper over them.
7. **Elegance:** choose the simplest correct design. If a fix feels hacky, stop and redesign it.
   Touch only what the task needs.
8. **If something goes sideways:** stop, re-plan in `tasks/todo.md`, and check in.

## Non-negotiable security rules

These rules exist because each one was broken in a real theft. Never relax one to make a test
pass. If one seems to block you, ask the owner.

1. **One source of OS randomness:** only `core/src/source` calls `getrandom`. Banned
   everywhere in shipped code: the `rand` crate family in `core/`, `Math.random`,
   `java.util.Random`, `kotlin.random.Random`, `arc4random_uniform` in app code,
   Python `random`, `mt19937`, `rand()`/`srand()`, and any hand-written PRNG.
   Games get their bytes from core's separate `game_random` call, which makes its own
   `getrandom` call and never touches the pool. `game_random` is never used for dice, D,
   nonces, passphrases or any pool input. The bans bind KeepCrypt's own code, checked in our
   sources by the grep gate and in the built app by a scan of our compiled classes; library
   classes our code never reaches (for example Kotlin's own `Random` inside its standard
   library) are allowed.
2. **Never narrow the pipe:** nothing between the pool and the seed is narrower than 256 bits.
   No truncation to `u32`/`u64`, no integer casts of secret material, no "reseed with 4 bytes".
3. **Fail closed:** no fallback source, no default value, no `unwrap_or*` and no
   catch-and-continue around entropy, health tests or known-answer tests. Any failure halts
   the session and wipes it.
4. **Hash, never XOR:** sources are absorbed as `source id (u16) || length (u64 BE) || data`
   into SHA-512, with fixed domain tags (below).
5. **Secrets stay secret:** use `zeroize`/`secrecy` wrappers with no `Debug`, `Display`, `Clone`
   or `Serialize`. Never log, print, persist, copy to the clipboard or render secrets outside
   protected screens. `core/` has no logging dependency.
6. **Typestate order:** `Collecting → Committed → Rolling → Sealed → (Checking) → Ready`. The
   sealed and checking states expose no mnemonic, device leg D, backup or export. Skip exists only
   in the sealed state; once a check starts, only a verified go-ahead reaches `Ready` and every
   other exit wipes the seed. Prove it with `trybuild` compile-fail tests.
7. **Seal:** computed only from the BIP39 seed with an empty passphrase, never from public keys.
8. **Files:** the only file ever written is the age v1 backup (scrypt only, log2 N = 18,
   generated 8-word passphrase). The only files ever read are `.age` backups and signed
   `.kcr` registry snapshots. Device and kernel interfaces are not files in this sense: the Pi
   firmware also reads `/dev/hwrng`, its root partition (for the boot hash) and fixed entries and
   patterns under `/proc` and `/sys` (the board and USB sticks), drives its GPIO and SPI device
   nodes and, only once a phase-2 sensor is switched on, the I2C node `/dev/i2c-1`, and mounts only
   the USB stick, at `/mnt/usb`. pi-firmware.md's Process rules list every
   path, and a grep gate holds the firmware to that list. Files the operating system keeps about
   an app (compiled code, runtime profiles, package records) are not files the app writes; the
   app's own storage stays empty, which an emulator test proves after every full ceremony.
9. **Apps:** Android has no `INTERNET` permission and sets `FLAG_SECURE` on every window,
   including dialogs and popups. iOS has no networking code and uses capture-state redaction,
   discard-on-screenshot and an app-switcher cover. No analytics, crash or ad SDKs.
10. **Test stubs never ship:** fake sources live behind the `test-sources` cargo feature and embed
    the marker string `KC_TEST_SOURCE_DO_NOT_SHIP`. The test registry key lives behind the
    separate `test-registry` feature, which `test-sources` turns on (never the reverse), and
    embeds the marker `KC_TEST_REGISTRY_DO_NOT_SHIP`. CI fails any release artifact that contains
    either marker, the test registry key or an unexpected RNG symbol. The Pi simulator
    (`pi/sim`), with its fake hwrng and stick, never ships: every simulator build embeds
    `KC_SIMULATOR_DO_NOT_SHIP`, and CI fails any release artifact that contains it.
11. **No home-made crypto:** use only the crates named in `docs/build-plan.md`. Adding any
    dependency needs owner approval and a `cargo vet` entry.
12. **No real seeds in tests:** use the vectors in `vectors/` only. Never commit secrets or keys.

## Domain constants (must match the docs and the verifier exactly)

```text
Pool tag            KCE/v1/pool
Commitment          C = SHA256("KCE/v1/commit" || D)
Seed (mixed mode)   E = SHA256("KCE/v1/seed" || D || len(R) as u64 BE || R)
Seed (dice only)    E = SHA256(R)                 # R = ASCII dice string, same as Coldcard
Seed length         default 12 words = first 128 bits of E (fills one KeepCrypt Hinge or Screw);
                    24 words = all 256 bits (needs two devices)
Seal code           Crockford base32 of top 130 bits of HMAC-SHA256(S, "KCE/v1/seal")
                    S = BIP39 PBKDF2 seed, empty passphrase
Seal tag            T = SHA256("KCE/v1/seal-tag" || ASCII(seal code: 26 chars, no grouping dashes))
Check nonce         n = 8 fresh bytes per check, carried in the check QR with T
Go-ahead code       G = Crockford base32 of first 40 bits of SHA256("KCE/v1/go" || T || n), 8 chars
Bucket proof        Merkle tree over 2^20 buckets (20-bit prefix of T); leaf = SHA256(0x00 ||
                    "KCE/v1/bucket" || prefix as 3 bytes || entries); node = SHA256(0x01 || l || r);
                    the snapshot's Ed25519 signature covers a header that holds the root
Dice quota          99 rolls (24 words), 50 rolls (12 words), 99 after a collision; 2.585 bits per roll
Pi device quota     getrandom(64) + 512 credited bits of health-tested raw /dev/hwrng
                    (hwrng credited at 4 bits per byte, H = 4 for health-test cutoffs, until lab data)
Braille (SeedBook)  UEB grade 1, one cell per letter, no contractions; insert faces 1-5 = first
                    five letters (blank faces are significant), face 6 = sequence number 01-12;
                    SeedBook number = 1-based BIP39 index 0001-2048; mirror pairs e/i d/f h/j r/w;
                    metal read-back of the first four letters of every word is mandatory
```

Braille cross-check vectors (from the KeepCrypt SeedBook_01): ABANDON 0001, ACT 0020 (a c t +
two blank faces), ACTION 0021, METAL 1121, WIRE 2018, ZOO 2048.

Seal test vector (`abandon` x11 + `about`): code `JXP3R-DXYAC-JZ1NA-X3RGQ-DJCJJN`,
T = `2b8103c8dd64611df5c8c28b8fbf864a1005372f5da06a5777f92708ce79cb5c`, Seal ID `5E0G7J6X`.
Go-ahead vector: that T with n = `0001020304050607` gives G = `CF94-BCAJ`.

## Commands

Create these in M0 and keep this list current as the repo grows.

```bash
# Run from Entropy/, the project root inside the keepcrypt monorepo (CI: .github/workflows/entropy-ci.yml).
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings   # the stubs and test key too
cargo test --workspace --locked      # the release configuration: no test feature
cargo test -p keepcrypt-core --locked --features test-sources   # stub, fault-injection and test-registry tests,
                                     # and the agreement test, which replays vectors/agreement.json on stub entropy
# Test features are switched on only like this, with -p, never in a manifest (canaries.sh enforces it).
# The Pi simulator (pi/sim; `cargo test --workspace` above is its release configuration):
cargo test -p keepcrypt-pi-sim --locked --features keepcrypt-core/test-registry   # the gate run, full drill
cargo test -p keepcrypt-pi-sim --locked --features keepcrypt-core/test-registry --test gate -- --ignored --exact capture_set   # captures in target/tmp/pi-sim-captures/<registry|release>/
                                     # (the configuration run): every scenario's PNG files in its own directory and
                                     # index.html (the record), and review.html with its copies in review/ (the owner's
                                     # review page of some of them, each QR code beside its string)
cargo run -p keepcrypt-pi-sim --locked -- live --out target/pi-sim-live   # Protected screens are placeholders;
                                     # one input a line on stdin: w a s d, an empty line (press), 1 2 3, tN (N s, no key);
                                     # any other line or command line ends it with exit status 2, printing nothing
cargo llvm-cov --locked -p keepcrypt-core --features test-sources --no-cfg-coverage --fail-under-lines 95 --summary-only
                                     # cargo-llvm-cov 0.9.1; the M1 gate is 95% of core's lines
TRYBUILD=overwrite cargo test -p keepcrypt-core --locked --test typestate   # only after a toolchain or trybuild bump,
                                     # or an owner-approved API change (M3's borrowing restart): regenerates the
                                     # pinned .stderr files; review the diff
cargo deny --locked check && cargo audit && cargo vet --locked   # plain `cargo vet` re-fetches imports
scripts/check-path-deps.sh           # every non-workspace crate comes from crates.io (no path or git overrides)
scripts/check-version.sh             # every crate, both apps and the Pi image name the workspace version (M7 B1)
scripts/check-version.sh --selftest # 51 cases: each site changed or removed in a copy must fail
python3 -I scripts/sbom.py --selftest  # 32 cases; the SBOMs (CycloneDX 1.6, M7 B2), one per artifact, from cargo metadata:
# python3 -I scripts/sbom.py workspace --metadata META --lock Cargo.lock --out OUT
# python3 -I scripts/sbom.py apk --metadata META_ANDROID_TRIPLE (x3) --lock Cargo.lock \
#   --classpath mobile/android/expected/shipping-runtime-classpath.txt --verification mobile/android/gradle/verification-metadata.xml --out OUT
# python3 -I scripts/sbom.py pi-image --metadata META_ARM --lock Cargo.lock --manifest $KC_WORK/out/legal-info/manifest.csv --out OUT
#   (META: cargo metadata --locked --format-version 1 [--filter-platform TRIPLE]; the manifest from make -C pi/os legal-info)
python3 -I scripts/release-notes.py --selftest   # 10 cases; release.yml (entropy-release.yml) writes the notes draft on a v* tag
python3 -I tools/verify/vectorgen.py --selftest   # 13 checks; also with /usr/bin/python3 -I (3.9, the floor)
# Generated vectors are regenerated, never hand-edited, then checked by --selftest:
python3 -I tools/verify/vectorgen.py --write-seal-vectors        # vectors/seal.json
python3 -I tools/verify/vectorgen.py --write-kat-vectors         # vectors/kat.json
python3 -I tools/verify/vectorgen.py --write-keepcrypt-vectors   # vectors/keepcrypt.json
python3 -I tools/verify/vectorgen.py --write-braille-vectors     # vectors/braille.json
python3 -I tools/verify/vectorgen.py --write-watchonly-vectors   # vectors/watchonly.json
python3 -I tools/verify/vectorgen.py --write-kcr-vectors         # vectors/kcr.json
python3 -I tools/verify/vectorgen.py --write-backup-vectors      # vectors/backup.json
python3 -I tools/verify/vectorgen.py --write-agreement-vectors   # vectors/agreement.json
# The shipped verifier, as a user runs it (also with /usr/bin/python3 -I); type only test values from vectors/:
python3 -I tools/verify/verify.py selftest           # its embedded known answers alone, one line per group
python3 -I tools/verify/verify.py mixed --words N    # N is 12 or 24: prompts for C, D and the rolls
python3 -I tools/verify/verify.py dice --words N     # prompts for the rolls of a dice-only run (Coldcard's too)
scripts/age-interop.py --core        # the age CLI against tools/verify/ and core, both directions, work factor 18
                                     # (needs age; CI: Ubuntu's 1.1.1). --generate rewrites age_cli_written.json
scripts/banned-api-check.sh          # grep gate for banned RNG, network and clipboard APIs, std's OS-seeded hashing
                                     # in core, ffi and pi/app, and the Shell category: no session, pool input or
                                     # clock in the games, game_random only in core and the games, one Session::new
                                     # in pi/app, and the release probe's game_random call; and the Device category:
                                     # pi/app's path literals only in device/paths.rs, file APIs, rppal and nix only
                                     # under device/, no process, thread or BufReader; and the Swift rules under
                                     # mobile/ios (M6 A1: RNG, network, clipboard, logging, storage, keyboard and
                                     # package APIs refused, the offline check's import and monitor, the secure
                                     # layer's UITextField and the document picker's writes each in its one file;
                                     # KC_TEST_HOOKS only in Swift, the test targets' settings and the app's
                                     # TestHooks configuration, which only the UI-test scheme names and never
                                     # archives; Swift, Objective-C and Xcode projects only under mobile/ios)
scripts/banned-api-check.sh --workflows ../.github/workflows   # every entropy-*.yml keeps the hardening: read-only
                                     # token, the three actions pinned by SHA, no secret, no fork-trusting trigger,
                                     # no expression in a run step (the path is the monorepo's, as CI's gates job runs it)
scripts/banned-api-check.sh --os-config pi/os   # the image's text-only configuration: Q35's inittab, the fstab's
                                     # options, cmdline.txt, config.txt, expected/linux.config against the fragment's
                                     # lists with one hwrng driver, and BusyBox with init and mount alone
scripts/banned-api-check.sh --selftest   # also builds the artifact fixtures (needs the pinned toolchain)
python3 -I pi/os/rootfs-prefix.py --selftest   # 4 checks: the rootfs prefix vector device/rootfs pins, recomputed
                                     # by the script that gives each image's, and each refusal; also with /usr/bin/python3 -I
sh pi/os/kconfig.sh --selftest       # the kernel allow-list on a stub tree: a forbidden option selected back on, a
                                     # required one dropped and a module left are each refused
# The stick driver's loop-device test (CI's test job: Linux, as root, #[ignore]d; the test binary is the one
# executable cargo reports for the bin target, run by its path, so sudo builds nothing). The stick is a 16 MiB
# FAT32 image on a loop device, named in KC_LOOP_DEV (/dev/loopN), KC_LOOP_RO (/sys/block/loopN/ro), KC_LOOP_MNT
# (an empty directory) and KC_MOUNTINFO (/proc/self/mountinfo); a missing one fails the test. Exactly 1 passed:
cargo test -p keepcrypt-pi --locked --bin keepcrypt-pi --no-run
sudo --preserve-env=KC_LOOP_DEV,KC_LOOP_RO,KC_LOOP_MNT,KC_MOUNTINFO target/debug/deps/keepcrypt_pi-HASH --ignored --exact device::usb::tests::loop_device
# Release-artifact scan (CI's cross job, per target T; on Linux and Android T builds with
# CARGO_TARGET_<T>_RUSTFLAGS='--cfg getrandom_backend="linux_getrandom"'):
cargo build --release --locked -p keepcrypt-core --lib --example release_probe --target T
scripts/banned-api-check.sh --artifact T target/T/release/libkeepcrypt_core.rlib target/T/release/examples/release_probe
# On the Pi target (T = arm-unknown-linux-gnueabihf; CC_arm_unknown_linux_gnueabihf and the
# CARGO_TARGET_ARM_UNKNOWN_LINUX_GNUEABIHF_LINKER set to Ubuntu's arm-linux-gnueabihf-gcc, AR_ to its ar and CFLAGS_
# to -march=armv6zk -mfpu=vfp -mfloat-abi=hard -marm, a stand-in: the shipped binary is the image workflow's) also
# pi/app's release rlib and its keepcrypt-pi binary, scanned with those two
# (clean; the binary's getrandom import, which the scan requires, is printed with llvm-nm -u first):
cargo build --release --locked -p keepcrypt-pi --lib --target T
cargo build --release --locked -p keepcrypt-pi --bin keepcrypt-pi --target T
scripts/banned-api-check.sh --artifact T target/T/release/libkeepcrypt_core.rlib target/T/release/examples/release_probe target/T/release/libkeepcrypt_pi.rlib target/T/release/keepcrypt-pi
# The test-registry simulator (CI's test job, T = x86_64-unknown-linux-gnu with the same cfg, its own target dir);
# exit 1 with exactly the registry marker, the simulator marker and the test key, and no stub marker:
cargo build --release --locked -p keepcrypt-pi-sim --bin keepcrypt-pi-sim --features keepcrypt-core/test-registry --target T --target-dir target/pi-sim-scan
scripts/banned-api-check.sh --artifact T target/pi-sim-scan/T/release/keepcrypt-pi-sim
# The Pi image (pi/os; CI: .github/workflows/entropy-pi-image.yml builds it on two fresh x86_64 runners and an arm64
# one, and compares). Every command runs in the pinned build container (M7 C1; pi/os/container/Dockerfile), with
# Docker on any host (linux/amd64; emulated on arm64): the checkout is /keepcrypt and the build directory /kc-work
# inside. KC_WORK, the host's build directory (absolute, outside Entropy/), holds Buildroot, the downloads, the
# crates and the build:
sh pi/os/container.sh build                          # the container: Debian by digest, snapshot.debian.org, rustup by SHA-256
sh pi/os/container.sh run make -C pi/os source       # the only target that uses the network: pinned Buildroot, every download, the crates
sh pi/os/container.sh run make -C pi/os image        # afresh in $KC_WORK/out, offline (a missing download fails it); prints the SHA-256
sh pi/os/container.sh repro-check                    # source and image in one fresh container, image in another; compares
sh pi/os/container.sh tools make -C pi/os scan       # after make image: --image-lists on the built image, then --image against expected/
# What CI's image legs run on their build, in this order (make scan runs the first and the last; the build's host
# mcopy, mdir and unsquashfs first on PATH:
# PATH="$KC_WORK/out/host/bin:$PATH"); IMG is $KC_WORK/out/images/keepcrypt-pi-0.1.0-st7789-240x240.img, KCONFIG the
# one $KC_WORK/out/build/linux-*/.config and BIN_SHA256 the SHA-256 of the keepcrypt-pi cargo built, in
# $KC_WORK/out/build/keepcrypt-pi-0.1.0/target/arm-unknown-linux-gnueabihf/release/ (so the packed binary is that file):
scripts/banned-api-check.sh --image-lists IMG KCONFIG          # the listing pi/os/expected/ was reviewed from; not a scan
scripts/banned-api-check.sh --selftest-image IMG KCONFIG       # the scan's positive controls, as mutations of the built image
scripts/banned-api-check.sh --image IMG pi/os/expected KCONFIG BIN_SHA256   # the scan; a hit fails the leg before
                                     # leg a's upload, so an uploaded image passed it
# The phone FFI (ffi/: keepcrypt-ffi, keepcrypt-guard, keepcrypt-jni, keepcrypt-capi), release and test-registry
# configurations (keepcrypt-capi's header test builds its staticlib for the host and reads it with llvm-nm):
cargo test -p keepcrypt-ffi -p keepcrypt-guard -p keepcrypt-jni -p keepcrypt-capi --locked
cargo test -p keepcrypt-ffi -p keepcrypt-guard -p keepcrypt-jni -p keepcrypt-capi --locked --features keepcrypt-core/test-registry
sh scripts/capi-exports.sh --selftest   # 10 cases: the archive's exports judged by member, a planted export among them
# CI's two iOS legs only (no xcrun on the owner's Mac): libkeepcrypt_capi.a in release and test-registry, the C probe
# ffi/capi/probe/probe.c linked against each with the SDK's clang and -dead_strip, --artifact T on each linked probe
# (the test-registry one exactly its registry marker and the test key), and the two archives' exports:
sh scripts/capi-exports.sh target/T/release/libkeepcrypt_capi.a target/capi-test-registry/T/release/libkeepcrypt_capi.a
# The iPhone app (mobile/ios; macOS arm64 with Xcode, DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer on the
# owner's Mac, whose xcode-select points at the Command Line Tools). The Rust library for each configuration, copied
# into mobile/ios/build/rust/FLAVOUR/TARGET/ (ignored by git), then the project's build and tests on the simulator:
sh scripts/ios-rust.sh shipping
sh scripts/ios-rust.sh withTestRegistry
xcodebuild -project mobile/ios/KeepCrypt.xcodeproj -scheme KeepCrypt-Shipping -configuration Shipping -destination 'platform=iOS Simulator,name=iPhone 17' CODE_SIGNING_ALLOWED=NO build test
xcodebuild -project mobile/ios/KeepCrypt.xcodeproj -scheme KeepCrypt-WithTestRegistry -configuration WithTestRegistry -destination 'platform=iOS Simulator,name=iPhone 17' CODE_SIGNING_ALLOWED=NO build test
# The UI tests with the app's test hooks (M6-5, M6-7: the TestHooks configuration, the test-registry library, the
# hooks compiled in; never archived, never scanned as a shipped app; its binary must hold KC_TEST_HOOKS_DO_NOT_SHIP):
xcodebuild -project mobile/ios/KeepCrypt.xcodeproj -scheme KeepCrypt-TestHooks -configuration TestHooks -destination 'platform=iOS Simulator,name=iPhone 17' CODE_SIGNING_ALLOWED=NO build test
# CI: .github/workflows/entropy-ios.yml (not a required check) runs these on macos-26 (Xcode 26.6, iOS 26.5) and
# macos-15 (Xcode 16.4, iOS 18.6), each leg as jobs: unit (both libraries, --selftest-ios-app, build-for-testing and
# test-without-building of each scheme on a simulator found by name, the TestHooks UI tests but the journeys,
# --ios-app on the Shipping and WithTestRegistry simulator apps and an unsigned Shipping device build, the TestHooks
# app's hooks marker, and the journeys' groups checked against KC_JOURNEYS) and journeys, one job a group
# (-only-testing of its TestHooks UI test classes, journeys-1 to journeys-6, each with its measured budget); each job
# builds its own Rust library. journeys-6 also runs DynamicTypeUITests on a narrow iPhone (an SE-size device type of
# the runner's image, made for the run); a failed journey prints the simulator's KeepCrypt crash and hang reports.
sh scripts/ios-rust.sh --selftest    # 12 cases on a stand-in cargo, uname and shasum (CI's gates job)
scripts/banned-api-check.sh --ios-app CONFIG APP mobile/ios/expected   # CONFIG Shipping or WithTestRegistry: a built
                                     # .app's Info.plist and privacy manifest against expected/, its own files alone, its
                                     # binary under the artifact rules (no hooks marker; the registry marker and test key
                                     # in WithTestRegistry alone), no network, clipboard or embedded library (macOS)
scripts/banned-api-check.sh --selftest-ios-app   # 37 cases on stand-in apps built with the SDK's clang and swiftc
                                     # (macOS with Xcode only; entropy-ios.yml runs it, the gates job cannot)
# The Android app (mobile/android; CI: .github/workflows/entropy-android.yml, not a required check; needs the
# Android SDK, NDK and JDK the workflow pins). Rust libraries for both flavours, then the strict Gradle build:
sh scripts/android-rust.sh shipping
sh scripts/android-rust.sh withTestRegistry
sh scripts/android-gradle.sh --dependency-verification strict :app:assembleShippingRelease :app:assembleWithTestRegistryRelease :app:assembleShippingReleaseAndroidTest :app:assembleWithTestRegistryReleaseAndroidTest :capture-control:assembleRelease :core-ffi:testAndroidHostTest :screens:testAndroidHostTest test
python3 -I scripts/android-deps-review.py classpath   # every Maven module on the shipped classpath, against expected/
sh scripts/android-deps-review.sh DIR   # the dependency review on a mirror of the locked artifacts (CI-only)
                                     # (8 transfers at once; a 429 or 5xx is fetched again next round, after a pause
                                     # of 15 s a round up to 120 s; 12 rounds at most, then it fails)
scripts/banned-api-check.sh --apk VARIANT APK mobile/android/expected MERGER_REPORT CERT_SHA256 mobile/android/app/src/VARIANT/jniLibs
                                     # VARIANT shipping or withTestRegistry: the manifest summary (no INTERNET), the
                                     # merger report, the signing cert, the native libraries and the dex reference scan
scripts/banned-api-check.sh --selftest-apk   # --apk's positive controls on stub APKs (INTERNET among them)
sh scripts/android-emulator.sh --part PART --booted API   # CI's leg jobs (CI-only): PART capture, journeys, ui or
                                     # registry on a booted API 34 or 36 emulator; its header lists what each runs
sh scripts/android-local.sh [--part PART] [APK_DIR]   # the same parts on the owner's Mac (kc37 AVD), reported as local
# Their selftests, each on stand-ins (no device, no SDK):
sh scripts/android-rust.sh --selftest
python3 -I scripts/android-deps-review.py --selftest   # needs gpg (CI's runner has it)
python3 -I scripts/android-frames.py --selftest       # the raw-frame checker the capture tests' recording uses
python3 -I scripts/android-age-check.py --selftest    # the age -d hand-off of BackupTest's backup (needs age)
sh scripts/android-instrument.sh --selftest
sh scripts/android-emulator.sh --selftest
sh scripts/android-handoff.sh --selftest
sh scripts/android-local.sh --selftest
sh scripts/banned-api-faults.sh      # the gate's fault check (CI's lint job): every tool the gate runs, faulted at every
                                     # place that runs it, must stop it with exit 2; run it after any change to the gate
scripts/canaries.sh                  # 102 checks: proves every gate still fires, the scan's positive controls included
```

## Definition of done (every task)

- [ ] Tests written first or alongside, and passing locally and in CI
- [ ] New behaviour covered by vectors where the docs define them
- [ ] Clippy, fmt, deny and the banned-API gate are clean
- [ ] Proof pasted into `tasks/todo.md` Review
- [ ] Would a security-minded staff engineer approve this diff?

## Git

- One branch per milestone (`m1-core`, `m2-verifier`, ...); small, focused commits.
- Never push to `main` directly; open a PR whose description lists the gate evidence.
- Never commit generated secrets, `.age` files from real ceremonies, or signing keys.
