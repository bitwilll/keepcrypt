// The iPhone's end of the microphone extra (M8 E1; docs/mobile-apps.md, "The camera and microphone extras"):
// AVFoundation's capture session with an audio data output, a session of its own beside the camera's, with
// raw PCM in the format the phone gives (no settings, no file, no recorder, no playback). Each buffer's bytes
// are copied once into a Secret, which the model hands to core and wipes; the buffer they were copied through
// is wiped here. Nothing is recorded, saved or logged. The microphone is asked for as its switch is turned on,
// and only if the phone has not been asked. The bounds and the halts are the model's (Ceremony.swift): a
// session that fails, is interrupted while the app is in front, or gives an empty or unreadable buffer reports
// failed. An input that cannot be made once access was granted ends the app, as the camera's does (rule 3).

import AVFoundation
import UIKit

final class MicrophoneSource: NSObject, ExtraSource, AVCaptureAudioDataOutputSampleBufferDelegate {
    private var report: ((ExtraReading) -> Void)?
    private var session: AVCaptureSession?
    private var output: AVCaptureAudioDataOutput?
    private var observers: [NSObjectProtocol] = []
    /// Bumped by each start and stop, so a prompt's late answer for an earlier start does nothing.
    private var generation = 0
    /// Where a session starts and stops, in that order, off the main thread.
    private let queue = DispatchQueue(label: "com.keepcrypt.entropy.microphone")

    func start(_ report: @escaping (ExtraReading) -> Void) {
        stop()
        self.report = report
        let current = generation
        switch AVCaptureDevice.authorizationStatus(for: .audio) {
        case .authorized:
            run()
        case .notDetermined:
            AVCaptureDevice.requestAccess(for: .audio) { [weak self] granted in
                DispatchQueue.main.async {
                    guard let self, self.generation == current else { return }
                    if granted {
                        self.run()
                    } else {
                        self.end(.refused)
                    }
                }
            }
        default:
            end(.refused)
        }
    }

    /// Stops it; a buffer already queued finds no receiver and is dropped uncopied.
    func stop() {
        generation += 1
        report = nil
        for observer in observers {
            NotificationCenter.default.removeObserver(observer)
        }
        observers = []
        output?.setSampleBufferDelegate(nil, queue: nil)
        output = nil
        if let session {
            queue.async { session.stopRunning() }
        }
        session = nil
    }

    /// The session, its microphone input and its sound's output, started.
    private func run() {
        guard let microphone = AVCaptureDevice.default(for: .audio) else {
            end(.missing)
            return
        }
        let session = AVCaptureSession()
        let input = makeInput(microphone)
        let output = AVCaptureAudioDataOutput()
        guard session.canAddInput(input), session.canAddOutput(output) else {
            end(.failed)
            return
        }
        session.addInput(input)
        session.addOutput(output)
        output.setSampleBufferDelegate(self, queue: .main)
        let center = NotificationCenter.default
        observers = [
            center.addObserver(forName: AVCaptureSession.runtimeErrorNotification, object: session, queue: .main) { [weak self] _ in
                self?.end(.failed)
            },
            center.addObserver(forName: AVCaptureSession.wasInterruptedNotification, object: session, queue: .main) { [weak self] _ in
                self?.end(UIApplication.shared.applicationState == .background ? .left : .failed)
            },
        ]
        self.session = session
        self.output = output
        report?(.started)
        queue.async { session.startRunning() }
    }

    /// The microphone's input; one that cannot be made ends the app (rule 3).
    private func makeInput(_ microphone: AVCaptureDevice) -> AVCaptureDeviceInput {
        do {
            return try AVCaptureDeviceInput(device: microphone)
        } catch {
            Ceremony.halt(.microphone)
        }
    }

    /// One buffer: its PCM to the model while it listens.
    func captureOutput(_ output: AVCaptureOutput, didOutput sampleBuffer: CMSampleBuffer, from connection: AVCaptureConnection) {
        guard let report, output === self.output else { return }
        guard let bytesPerSecond = MicrophoneSource.bytesPerSecond(sampleBuffer), let sound = MicrophoneSource.pcm(sampleBuffer) else {
            end(.failed)
            return
        }
        report(.sound(sound, bytesPerSecond: bytesPerSecond))
    }

    /// The buffer's bytes in a second, from its format; nil when it is not linear PCM or the format is not whole.
    static func bytesPerSecond(_ buffer: CMSampleBuffer) -> Int? {
        guard let description = CMSampleBufferGetFormatDescription(buffer),
            let format = CMAudioFormatDescriptionGetStreamBasicDescription(description)?.pointee,
            format.mFormatID == kAudioFormatLinearPCM, format.mBytesPerFrame > 0,
            let rate = Int(exactly: format.mSampleRate.rounded()), rate > 0
        else { return nil }
        let (bytes, overflow) = rate.multipliedReportingOverflow(by: Int(format.mBytesPerFrame))
        return overflow ? nil : bytes
    }

    /// The buffer's bytes; nil when it is empty, larger than the model takes in all, or cannot be copied.
    static func pcm(_ buffer: CMSampleBuffer) -> Secret? {
        guard let block = CMSampleBufferGetDataBuffer(buffer) else { return nil }
        let size = CMBlockBufferGetDataLength(block)
        guard size > 0, size <= microphoneBytes else { return nil }
        let bytes = UnsafeMutableRawPointer.allocate(byteCount: size, alignment: 1)
        let copied = CMBlockBufferCopyDataBytes(block, atOffset: 0, dataLength: size, destination: bytes) == kCMBlockBufferNoErr
        let sound = copied ? Secret(copying: bytes, count: size) : nil
        let wiped = memset_s(bytes, size, 0, size) == 0
        bytes.deallocate()
        guard wiped else { Ceremony.halt(.bridge) }
        return sound
    }

    /// It stops, then says why, once.
    private func end(_ why: ExtraReading) {
        let report = self.report
        stop()
        report?(why)
    }
}
