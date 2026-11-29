// The iPhone's end of the camera extra (M8 E1; docs/mobile-apps.md, "The camera and microphone extras"):
// AVFoundation's capture session with a video data output and no preview layer, so nothing the camera sees is
// drawn. Each frame's luminance plane (640 x 480, or 352 x 288 where the phone does not offer that) is copied
// once into a Secret, which the model hands to core and wipes; the buffer it was copied through is wiped here.
// Nothing is recorded, saved or logged. The camera is asked for as its switch is turned on, and only if the
// phone has not been asked. The bounds and the halts are the model's (Ceremony.swift): a session that fails,
// is interrupted while the app is in front, or gives a frame that is not its shape reports failed. An input
// that cannot be made once access was granted ends the app, as GoAheadScanner's does (rule 3).

import AVFoundation
import UIKit

final class CameraSource: NSObject, ExtraSource, AVCaptureVideoDataOutputSampleBufferDelegate {
    /// The luminance plane in full range and an interleaved chroma plane, which is never read.
    private static let format = kCVPixelFormatType_420YpCbCr8BiPlanarFullRange

    private var report: ((ExtraReading) -> Void)?
    private var session: AVCaptureSession?
    private var output: AVCaptureVideoDataOutput?
    private var observers: [NSObjectProtocol] = []
    /// Bumped by each start and stop, so a prompt's late answer for an earlier start does nothing.
    private var generation = 0
    /// Where a session starts and stops, in that order, off the main thread.
    private let queue = DispatchQueue(label: "com.keepcrypt.entropy.camera")

    func start(_ report: @escaping (ExtraReading) -> Void) {
        stop()
        self.report = report
        let current = generation
        switch AVCaptureDevice.authorizationStatus(for: .video) {
        case .authorized:
            run()
        case .notDetermined:
            AVCaptureDevice.requestAccess(for: .video) { [weak self] granted in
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

    /// Stops it; a frame already queued finds no receiver and is dropped uncopied.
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

    /// The session, its camera input and its frames' output, started.
    private func run() {
        guard let camera = AVCaptureDevice.default(for: .video) else {
            end(.missing)
            return
        }
        let session = AVCaptureSession()
        let input = makeInput(camera)
        let output = AVCaptureVideoDataOutput()
        guard session.canAddInput(input) else {
            end(.failed)
            return
        }
        session.addInput(input)
        if session.canSetSessionPreset(.vga640x480) {
            session.sessionPreset = .vga640x480
        } else if session.canSetSessionPreset(.cif352x288) {
            session.sessionPreset = .cif352x288
        } else {
            end(.failed)
            return
        }
        guard session.canAddOutput(output) else {
            end(.failed)
            return
        }
        session.addOutput(output)
        guard output.availableVideoPixelFormatTypes.contains(CameraSource.format) else {
            end(.failed)
            return
        }
        output.videoSettings = [kCVPixelBufferPixelFormatTypeKey as String: CameraSource.format]
        output.alwaysDiscardsLateVideoFrames = true
        output.setSampleBufferDelegate(self, queue: .main)
        let center = NotificationCenter.default
        observers = [
            center.addObserver(forName: AVCaptureSession.runtimeErrorNotification, object: session, queue: .main) { [weak self] _ in
                self?.end(.failed)
            },
            center.addObserver(forName: AVCaptureSession.wasInterruptedNotification, object: session, queue: .main) { [weak self] note in
                let reason = note.userInfo?[AVCaptureSessionInterruptionReasonKey] as? Int
                let away = reason == AVCaptureSession.InterruptionReason.videoDeviceNotAvailableInBackground.rawValue
                self?.end(away || UIApplication.shared.applicationState == .background ? .left : .failed)
            },
        ]
        self.session = session
        self.output = output
        report?(.started)
        queue.async { session.startRunning() }
    }

    /// The camera's input; one that cannot be made ends the app (rule 3).
    private func makeInput(_ camera: AVCaptureDevice) -> AVCaptureDeviceInput {
        do {
            return try AVCaptureDeviceInput(device: camera)
        } catch {
            Ceremony.halt(.camera)
        }
    }

    /// One frame: its luminance to the model while it listens.
    func captureOutput(_ output: AVCaptureOutput, didOutput sampleBuffer: CMSampleBuffer, from connection: AVCaptureConnection) {
        guard let report, output === self.output else { return }
        guard let pixels = CMSampleBufferGetImageBuffer(sampleBuffer), let frame = CameraSource.luminance(pixels) else {
            end(.failed)
            return
        }
        report(.frame(frame))
    }

    /// pixels' luminance plane, row by row with no row's padding; nil when pixels is not the format asked for,
    /// is empty, or is larger than the model takes.
    static func luminance(_ pixels: CVPixelBuffer) -> Secret? {
        guard CVPixelBufferGetPixelFormatType(pixels) == format, CVPixelBufferGetPlaneCount(pixels) == 2,
            CVPixelBufferLockBaseAddress(pixels, .readOnly) == kCVReturnSuccess
        else { return nil }
        defer { CVPixelBufferUnlockBaseAddress(pixels, .readOnly) }
        let width = CVPixelBufferGetWidthOfPlane(pixels, 0)
        let height = CVPixelBufferGetHeightOfPlane(pixels, 0)
        let stride = CVPixelBufferGetBytesPerRowOfPlane(pixels, 0)
        guard let base = CVPixelBufferGetBaseAddressOfPlane(pixels, 0), width > 0, height > 0, stride >= width,
            width <= cameraFrameBytes, height <= cameraFrameBytes / width
        else { return nil }
        let size = width * height
        let plane = UnsafeMutableRawPointer.allocate(byteCount: size, alignment: 1)
        for row in 0..<height {
            memcpy(plane + row * width, base + row * stride, width)
        }
        let frame = Secret(copying: plane, count: size)
        let wiped = memset_s(plane, size, 0, size) == 0
        plane.deallocate()
        guard wiped else { Ceremony.halt(.bridge) }
        return frame
    }

    /// It stops, then says why, once.
    private func end(_ why: ExtraReading) {
        let report = self.report
        stop()
        report?(why)
    }
}
