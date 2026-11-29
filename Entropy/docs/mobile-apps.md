# Mobile apps (Android and iPhone)

## Role and honest limits

The phone apps run the same core and the same ceremony as the Pi, but a phone is a networked, general-purpose computer, so the Pi stays the recommended device for long-term family savings.

| Use the phone app for | Prefer the Pi for |
| --- | --- |
| Smaller or everyday wallets | Life savings and inheritance wallets |
| Checking a Pi or Coldcard ceremony with the built-in verifier | Anything where an OS-level compromise is in your threat model |
| Checking that an encrypted backup restores | Users who cannot keep the phone offline during the ceremony |

**What no app can stop:** malware with OS-level control, a second camera pointed at the screen, or a rooted or jailbroken device. The app says this on its first screen in plain words and requires airplane mode on and Wi-Fi off during a ceremony.

## Architecture

Both apps are thin shells over `keepcrypt-core`. The screens are written with Compose Multiplatform in shared modules and built for Android in M5; The iPhone's screens are SwiftUI (Q86), written over the same bridge, so the flow is written twice, in Kotlin and in Swift, and one shared table of screens holds both to the same list. The screens reach the core through a small hand-written bridge: `keepcrypt-ffi`, the safe layer that holds every rule and no unsafe code, with one boundary crate per platform under it (`keepcrypt-jni` for Android, over `keepcrypt-guard`, the one panic catch; `keepcrypt-capi` for iPhone, a C ABI over the same guard); no seed logic is written twice, and no seed ever leaves memory unencrypted. On Android three residuals, accepted for the M7 audit, limit that promise: Java's moving garbage collector and text caches can keep copies of the text on screen that nothing can wipe; a native abort (a panic inside a destructor, an allocation failure, a stack overflow) writes a crash dump that can include memory near the crash; and a vendor's swap to flash (for example Samsung's RAM Plus) is outside the app's control. On the iPhone four residuals, also accepted for the M7 audit, limit it: Swift's strings and the text SwiftUI draws cannot be wiped; an unexpected Swift trap ends the app with a system crash report that can name where it stopped; a screenshot cannot be blocked, only answered by a discard; and VoiceOver reads the words, passphrases and D aloud or to a braille display, as TalkBack does, while iOS has no accessibility-data-sensitive mark to keep other assistive services from them.

| Concern | Android | iPhone |
| --- | --- | --- |
| UI | Compose Multiplatform, shared | SwiftUI (Q86) |
| Minimum OS | Android 14 (API 34) | iOS 17 |
| Core | `libkeepcrypt.so` (`keepcrypt-jni` over `keepcrypt-ffi`) built with plain `cargo` and the NDK's clang (arm64-v8a, armeabi-v7a, x86\_64); hand-written JNI over `jni-sys`, no generated bindings | `libkeepcrypt_capi.a` (`keepcrypt-capi` over `keepcrypt-ffi`) built with plain `cargo` (aarch64-apple-ios, aarch64-apple-ios-sim); a hand-written C header, no generated bindings |
| Modules | `:app`, `:secure-ui` (secure activity base, capture monitors), `:core-ffi`, `:screens` (shared) | One Xcode app target and its test targets; no Swift packages |
| Capture protection | `FLAG_SECURE` on every window, including dialogs | Capture-state redaction, screenshot discards the session, secure-layer rendering |
| Network | No `INTERNET` permission in the manifest | No networking code or SDKs; offline check before a ceremony |
| Storage | Nothing persisted; `allowBackup="false"` | Nothing persisted |
| Backup export | Storage Access Framework "create document" | Document picker export |
| Text entry | In-app pads only, never the system keyboard: a dice pad; a letter pad for the first four letters of a word, which core completes, so no word list leaves core; pads for the go-ahead code and the BIP39 passphrase | Same |
| Collision check | Signed snapshot opened with the file picker (works in airplane mode), or a check QR for a second device, with the go-ahead QR scanned back by the camera or its code typed | Same |
| Braille | Insert view with five braille faces per word, metal read-back; TalkBack braille displays: each Protected pad key carries its letter, marked accessibility-data sensitive as the words are, so a ceremony can be finished with TalkBack; the screen under the 30-second cover and the idle warning is hidden from accessibility; reading (accessibility focus) counts as input for the idle rule | Same; VoiceOver braille displays |
| Watch-only export | Account and descriptor QR codes on a protected screen; never a file | Same |

**Session lifetime.** One `CeremonyModel` owns the FFI session (the shared Kotlin one on Android, a Swift one on iPhone, held to the same screens by one table). Every screen is Protected or Public, with the Pi's list (pi-firmware.md, "Protected screens and idle"): Protected screens are the words in insert view and overview (in the ceremony and in "Check a backup"), the read-back entry and mismatch screens, the backup passphrase with its confirm and wrong-pick screens, BIP39-passphrase and backup-passphrase entry, D, the registration QR, the collision-report QR, and the account and descriptor QRs; everything else is Public, the dice screen and the check QR included. A Protected screen is entered through the privacy gate ("I'm alone, show words"), which is part of that screen though it shows no secret (Q82: on a gate too, leaving the app discards the seed at once and 30 seconds without input cover it). A Protected screen is covered after 30 seconds without input (one tap uncovers it and the session stays), and the Pi's idle rule applies on every screen: a warning at 9 minutes without input and a wipe at 10. Leaving the app on any Protected screen discards the seed; on a Public screen the app shows a privacy cover and wipes after 60 seconds in the background or, if Android froze it, when it is next opened, before anything shows (Q75).

**When something fails (Android).** The Pi's rule (pi-firmware.md, "Finish and halts"). Every error that ended a session, and every known-answer-test, entropy-source, health-test, internal or export-self-check error from any core call, wipes everything the app holds and ends on a stop screen that names the failure in fixed text and holds no secret; its only action closes the app, and the next start reruns the self-test before any ceremony. A Rust panic is caught once, at the bridge (`keepcrypt-guard`), and halts the same way. Only refusals of what the user or a file supplied return to their own screen, naming the refusal in fixed text: a wrong go-ahead code, a read-back mismatch, a wrong backup passphrase or unrecognised entry, an empty BIP39 passphrase, a refused backup file or snapshot. An unexpected Kotlin exception wipes everything and ends the process at once, with no dialog and no crash report, since a crash message could hold secrets; Android's own crash log in memory still records the exception's type and stack (Q75), and a native abort is the residual named above.

## Screen capture protection: Android

Android can block screenshots and recordings outright: `FLAG_SECURE` makes screenshots come out blank and keeps the window off casts and non-secure displays ([Android Developers](https://developer.android.com/security/fraud-prevention/activities)). KeepCrypt sets it on every window before any content is drawn.

```kotlin
abstract class SecureActivity : ComponentActivity() {
    private val recordingCallback = Consumer<Int> { state ->
        ceremony.onRecordingChanged(state == WindowManager.SCREEN_RECORDING_STATE_VISIBLE)
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        // Before any content: blank screenshots, block recording and casting.
        window.setFlags(WindowManager.LayoutParams.FLAG_SECURE, WindowManager.LayoutParams.FLAG_SECURE)
        window.setHideOverlayWindows(true)                 // API 31, HIDE_OVERLAY_WINDOWS permission
        setRecentsScreenshotEnabled(false)                 // API 33
        super.onCreate(savedInstanceState)
    }

    override fun onStart() {
        super.onStart()
        if (Build.VERSION.SDK_INT >= 35) {                 // DETECT_SCREEN_RECORDING permission
            recordingCallback.accept(windowManager.addScreenRecordingCallback(mainExecutor, recordingCallback))
        }
    }

    override fun onStop() {
        if (Build.VERSION.SDK_INT >= 35) windowManager.removeScreenRecordingCallback(recordingCallback)
        super.onStop()
    }
}
```

**Rules for Claude Code.**

- Compose dialogs and popups create their own windows: pass `securePolicy = SecureFlagPolicy.SecureOn` in every `DialogProperties` and `PopupProperties`.
- When the recording callback reports visible (Android 15+), replace words with a redacted placeholder as a second layer.
- Mark the word views `accessibilityDataSensitive` (API 34, the minimum) so only genuine accessibility tools can read them.
- Never the system keyboard: dice use a 1 to 6 pad, words a letter pad for their first four letters (core completes them), and the go-ahead code and the BIP39 passphrase their own pads. Android's own docs warn keyboard taps can leak on older versions, one reason for a recent minSdk.
- **Test:** on each Protected screen, CI's shell screenshot (`screencap`) must return a blank window and its shell screen recording must show it blank, on every app build on CI's emulators; one real phone at each app milestone's gate; a Pixel and a Samsung before every release.

## Screen capture protection: iPhone

iOS offers no public API that blocks screenshots, so the iPhone app stacks four layers and treats any screenshot during a ceremony as a reason to throw that seed away. Because the seed is not yet funded, discarding it costs the user only a few minutes.

| Layer | API | Effect | Limit |
| --- | --- | --- | --- |
| Capture redaction | SwiftUI `isSceneCaptured`; UIKit `sceneCaptureState` ([Apple](https://developer.apple.com/documentation/swiftui/protecting-sensitive-content-when-screen-sharing.md)) | Words replaced while recording, mirroring or remote control is active | Developers report cases where the state reads inactive while recording continues ([Apple forums](https://developer.apple.com/forums/thread/817446)) |
| Screenshot response | `UIApplication.userDidTakeScreenshotNotification` | Fires after a screenshot; the app wipes the session and starts over | Cannot stop the screenshot itself |
| Secure-layer rendering | Words drawn inside the layer of a `UITextField` with `isSecureTextEntry` | iOS leaves secure-entry content out of screenshots and recordings | Undocumented behavior; retest on every iOS release; never the only layer |
| App-switcher cover | Cover view whenever `scenePhase` is not `.active` | The task-switcher snapshot shows the cover | None significant |

```swift
struct SeedWordsView: View {
    @Environment(\.isSceneCaptured) private var isSceneCaptured
    @Environment(\.scenePhase) private var scenePhase
    @ObservedObject var ceremony: CeremonyModel

    var body: some View {
        Group {
            if isSceneCaptured || scenePhase != .active {
                RedactedCover(text: "Hidden while the screen is recorded. Stop the recording to go on.")
            } else {
                SecureLayer { WordGrid(words: ceremony.visibleWords) }  // secure-entry rendering
            }
        }
        .textSelection(.disabled)
        .onReceive(NotificationCenter.default.publisher(
            for: UIApplication.userDidTakeScreenshotNotification)) { _ in
            ceremony.discardAfterScreenshot()   // wipe and explain why a new seed is needed
        }
    }
}
```

**Rules for Claude Code.**

- Apply the same view wrapper to the backup passphrase, reveal-D, seal code, registration and watch-only QR screens.
- Words appear only after the user taps "I'm alone, show words" and hide again after 30 seconds without input. One tap shows them again without ending the session, so slow insert punching is never cut short.
- **Test** on every supported iOS version: screen recording from Control Center, AirPlay mirroring, and a hardware screenshot on each sensitive screen. Recordings must show the cover or a blank area; a screenshot must end the session.

## No network, no cloud backup, no clipboard

The seed exists only in the app's memory during the ceremony; the only thing that ever leaves the app is the encrypted backup file the user explicitly saves.

| Guard | Android | iPhone | CI check |
| --- | --- | --- | --- |
| No network | `INTERNET` permission absent, so the OS refuses sockets | No networking code or third-party SDKs | Android: merged-manifest permission dump; iOS: grep gate rejects `URLSession`, `NWConnection`, `CFNetwork` |
| Offline during ceremony | Require airplane mode on and Wi-Fi off (`Settings.Global` `AIRPLANE_MODE_ON` and `WIFI_ON`; Wi-Fi can come back on inside airplane mode); going online wipes the session; Bluetooth may stay on for braille displays | `NWPathMonitor` must report no usable path | UI test with network on must block the ceremony; Android: turning Wi-Fi on during a ceremony must wipe it |
| No OS backup | `allowBackup="false"`, `fullBackupContent="false"`, `dataExtractionRules` excluding everything | Nothing persisted, so nothing for iCloud to copy | Lint rule on manifest |
| No clipboard | Never call `setPrimaryClip`; text selection disabled | Never write `UIPasteboard`; `.textSelection(.disabled)` | Grep gate on clipboard APIs |
| No analytics or crash SDKs | None in dependencies | None; App Privacy label "Data Not Collected" | Dependency allow-list |
| Memory | Session wiped on discard, finish or timeout | Same | FFI tests assert wipe on every exit path |

**Collision checks stay offline too.** The app never goes online to check a seal: it reads a signed snapshot through the file picker, or shows a check QR for a second device and takes the go-ahead back by camera or typed code. Camera permission is asked for only when the user scans a go-ahead QR or turns on the camera extra, and microphone permission only when the user turns on the microphone extra. Registration uses the same second-device QR.

## Entropy sources on phones

Phones do not expose a raw hardware noise source to apps, so the device leg is the OS CSPRNG through the core's `getrandom`, and 50 or 99 dice rolls (12 or 24 words) remain mandatory in the default mode.

| Source | Android | iPhone | Credit |
| --- | --- | --- | --- |
| OS CSPRNG | `getrandom` syscall via the core | System CSPRNG via the core's `getrandom` | Device leg (256 bits by policy) |
| Physical dice | In-app 1 to 6 pad | Same | User leg, 2.585 bits per roll |
| Touch and button timing | Event timestamps in nanoseconds | Same | Mixed in, zero credit |
| Motion sensors | `SensorManager` accelerometer and gyroscope | Core Motion accelerometer and gyroscope | Mixed in, zero credit |
| Camera frames (luminance as the phone gives it, lens covered) | Optional, off by default; camera permission | Optional, off by default; camera permission | Mixed in, zero credit |
| Microphone raw PCM | Optional, off by default; microphone permission | Optional, off by default; microphone permission | Mixed in, zero credit |
| Snake (Tetris later) | Optional waiting screen; its food from core's `game_random` (its own `getrandom` call), never the pool | Same | Only their touch timing is mixed in |

**The camera and microphone extras.** Two switches on Device entropy, off at every ceremony. Turning one on asks for its permission if the phone has not given it; refused or missing, the switch stays off and the ceremony goes on without it. On, it takes at most 30 frames, or 2 seconds of sound, straight into the session as an uncredited extra before the commitment, and stops; it also stops when switched off, when the screen is left and when the app is left. Nothing is recorded, saved, shown or sent, every buffer is wiped, and a source that was started and then fails halts the session. The phone's own camera and microphone indicators show while one runs.

**Snake.** "Play while you wait" on Device entropy opens it, in the default mode only. The game holds no path to the pool: its food comes from core's `game_random`, 32 bytes at a time, and an error from that call halts the session. While it is open the touches still reach the pool as on Device entropy, and motion and a camera or microphone that is on run on. Its moves are no input, so the idle warning and wipe come as ever. It closes by Leave or the system Back, when the app is left, and with the screen whenever the session ends, so it is never open at the commitment.

The app explains the default mode in one sentence: "Your seed is safe if either your phone or your dice are honest."

## Encrypted backup only

The apps can save exactly one thing: the age-encrypted backup file defined in the build plan, written to a location the user picks and verified by reading it back. Words on paper remain the primary backup, and the app says so.

**Saving.**

1. The core generates an 8-word backup passphrase; it is shown on a protected screen, written on paper, and 2 words are confirmed.
2. The core encrypts in memory; the app never holds plaintext in a file.
3. Android opens the system "create document" picker (`ActivityResultContracts.CreateDocument`) and writes the bytes to the returned URI. iPhone uses `.fileExporter` with an in-memory document.
4. The app reads the saved file back, decrypts it in memory and compares the fingerprint before showing "Backup verified." If the write or the read-back fails, it says so and asks the user to delete the partial file, since an app cannot always delete a document the system picker gave it.
5. The save screen says, in one line, that a cloud folder is allowed and what that means: the passphrase is what protects the file, so keep it on paper, away from the file.

**Never offered:** share sheet, copy, a QR code of the words (SeedQR), image, Photos, email, plaintext text file, or any export of the words themselves.

**Checking a backup.** Open a `.age` file from the picker, enter the passphrase on the in-app letter pad (the first four letters of each word, as on the Pi), and the app shows the fingerprint and "Backup OK." on a Public screen. Words appear only if the user asks: Show words opens the words screens through the privacy gate.

**Reading a snapshot.** The file picker also opens `.kcr` registry snapshots. The app checks the Ed25519 signature against the pinned key and keeps the snapshot in memory only; it is the only file type the app reads besides `.age` backups.

## Screens and user flow

The phone ceremony mirrors the Pi screen for screen, so one user guide and one verifier cover all three platforms.

1. **First launch.** What the app does, what no phone app can protect against, and a pointer to the Pi build for life savings.
2. **Self-test.** Core known-answer tests; a failure blocks every ceremony.
3. **Go offline.** Shows the airplane-mode and Wi-Fi state; the Start button stays disabled until both say offline.
4. **Home.** New seed, Dice-only seed, Check a backup, Load registry snapshot, Verify another device's ceremony, About.
5. **Length.** 12 words (default; fills one KeepCrypt Hinge or Screw) or 24.
6. **Device entropy.** Motion and touch extras are mixed in, and the camera and microphone if switched on, with optional Snake (Tetris later); the OS CSPRNG is read at the commitment.
7. **Commitment.** C as 16 groups of 4 hex characters.
8. **Dice.** 1 to 6 pad with undo; count and bits only, never the roll history.
9. **Check for collisions.** The same prompt and seal card as the Pi: automatic with a loaded snapshot; otherwise the user scans the check QR with the website or the offline checker app on a second device, then scans the go-ahead QR back with the camera (works in airplane mode) or types the go-ahead code. Only a verified go-ahead reveals the words; a Stop wipes the session unseen and offers "Add fresh entropy", and "Cannot check" wipes it and offers "Start again". Both restart through `Wiped::restart`, never a fresh `Session::new`, as on the Pi.
10. **Show words.** "I'm alone, show words," then one word per page in insert view on the protected screen: the word, its SeedBook number and five braille faces, with blank faces and mirror pairs flagged.
11. **Read-back from the metal.** First four letters of every punched insert (or paper word), compared with the seed.
12. **Wallet summary.** Fingerprint and first receive address.
13. **Encrypted backup (optional).** Passphrase, save, read-back verification.
14. **Watch-only export (optional).** Account QR for Sparrow and descriptor QR for Bitcoin Core.
15. **Register seal (optional, once).** Registration QR for a second device.
16. **Reveal D (optional).** Verification runs only. D is shown as 16 groups of 4 hex characters, like C.
17. **Finish.** The SeedBook "before you walk away" checklist; the session is wiped and the app returns to Home.

**Verify another device** runs the offline verifier inside the app: enter C, D and the rolls from a disposable KeepCrypt Pi run, or just the rolls from a Coldcard dice-only run, and compare the words.

## Store distribution and reproducible builds

Ship open source first and through the stores second, and be explicit about which builds users can reproduce.

| Channel | Requirement or note |
| --- | --- |
| Apple App Store | Guideline 3.1.5(i) allows wallet apps only from developers enrolled as an organization, so register a legal entity (for example a KeepCrypt foundation) before submission ([guideline summary](https://conductatlas.com/platform/apple/apple-app-store-review-guidelines/provision/CA-P-018935/crypto-wallet-apps-require-organization-developer-enrollment/)) |
| iOS reproducibility | Not achievable today because the store re-signs binaries; publish source, Xcode version and build steps |
| F-Droid | Builds from source and supports reproducible Android builds; the preferred Android channel |
| GitHub releases | Signed APK plus SHA-256 sums, matching the F-Droid build |
| Google Play | Check Play's current policies for crypto wallet apps before submitting; this was not verified for this doc |
| Labels | iOS App Privacy "Data Not Collected"; Play Data safety "No data collected or shared" |

## Sources

- [Android Developers: Secure sensitive activities (FLAG\_SECURE, HIDE\_OVERLAY\_WINDOWS)](https://developer.android.com/security/fraud-prevention/activities)
- [Guardsquare: Android 15 screen recording detection](https://www.guardsquare.com/blog/android-15-screen-spying-protection)
- [Android source: screen recording callback API](https://android.googlesource.com/platform/frameworks/base/+/c3aa8fee8c99%5E%21)
- [Apple: Protecting sensitive content when screen sharing is active](https://developer.apple.com/documentation/swiftui/protecting-sensitive-content-when-screen-sharing.md)
- [Apple: sceneCaptureState](https://developer.apple.com/tutorials/data/documentation/uikit/uitraitcollection/scenecapturestate.md)
- [Apple Developer Forums: capture state reads inactive during recording](https://developer.apple.com/forums/thread/817446)
- [App Store guideline 3.1.5(i) summary](https://conductatlas.com/platform/apple/apple-app-store-review-guidelines/provision/CA-P-018935/crypto-wallet-apps-require-organization-developer-enrollment/)
- [age v1 specification (C2SP)](https://age-encryption.org/v1)
