package com.keepcrypt.entropy.extras

import android.Manifest
import android.content.Context
import android.content.pm.PackageManager
import android.graphics.ImageFormat
import android.hardware.camera2.CameraAccessException
import android.hardware.camera2.CameraCaptureSession
import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.CameraDevice
import android.hardware.camera2.CameraManager
import android.hardware.camera2.CameraMetadata
import android.hardware.camera2.params.OutputConfiguration
import android.hardware.camera2.params.SessionConfiguration
import android.media.ImageReader
import android.os.Handler
import android.os.HandlerThread
import android.os.Looper
import com.keepcrypt.entropy.camera.reduceLuminance
import com.keepcrypt.entropy.screens.EXTRA_FRAMES
import com.keepcrypt.entropy.screens.ExtraSource
import com.keepcrypt.entropy.screens.ExtraStop
import com.keepcrypt.entropy.screens.FrameSize
import com.keepcrypt.entropy.screens.smallestFrame
import kotlin.concurrent.Volatile

/**
 * The Android end of the camera extra's seam (M8 Stage E1; docs/mobile-apps.md, "The camera and
 * microphone extras"): Camera2 into an ImageReader, with no preview, as the go-ahead scanner's. Each
 * YUV_420_888 frame's luminance (its Y plane, a byte a pixel as the phone gives it) is reported on the
 * main thread and nothing else is read; the model mixes it into the pool with no credit and zeroes it.
 *
 * - The back camera, or else the first that offers a size between 320x240 and 640x480, at the smallest
 *   (smallestFrame): none, or no camera at all, is Missing. At most EXTRA_FRAMES frames are reported a run.
 * - Every Camera2 call runs on the source's own HandlerThread behind the run's stop flag (step), and the
 *   run's release runs there after any call already queued, so no call reaches a closed device, session
 *   or reader. The thread stays for the source's life: a device that opens after its run ended still
 *   finds its callback's thread, and is closed there at once.
 * - A camera that cannot be opened, errors or disconnects ends the run (Failed), which halts the
 *   session; a frame or an end after stop is dropped. Nothing is logged, stored or kept.
 */
internal class PhoneCamera(private val context: Context) : ExtraSource {
    private val main = Handler(Looper.getMainLooper())

    /** The source's thread, from its first run. Main thread only. */
    private var handler: Handler? = null

    /** The run going on, from start until stop. Main thread only. */
    private var run: Run? = null

    override fun allowed(): Boolean = context.checkSelfPermission(Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED

    override fun start(report: (sample: ByteArray) -> Unit, stopped: (why: ExtraStop) -> Unit) {
        stop()
        val camera = handler ?: cameraThread().also { handler = it }
        val started = Run(camera, report, stopped)
        run = started
        camera.post { started.open() }
    }

    override fun stop() {
        val current = run ?: return
        run = null
        current.end()
    }

    private fun cameraThread(): Handler {
        val started = HandlerThread("camera extra")
        started.start()
        return Handler(started.looper)
    }

    /** The camera a run opens: its id and frame size, and whether it faces back. */
    private class Choice(val id: String, val size: FrameSize, val back: Boolean)

    /** One run. ended is set once, by stop on the main thread or by the run's own end on the source's; the rest is the source's thread's. */
    private inner class Run(
        private val camera: Handler,
        private val report: (ByteArray) -> Unit,
        private val stopped: (ExtraStop) -> Unit,
    ) {
        @Volatile
        private var ended = false

        private var device: CameraDevice? = null
        private var session: CameraCaptureSession? = null
        private var reader: ImageReader? = null
        private var handed = 0

        /** stop's end, on the main thread: no step runs after this, and the release follows any step already queued. */
        fun end() {
            ended = true
            camera.post { release() }
        }

        /** The run's own end, on the source's thread: why goes to the model, which stops the source (and so releases it). */
        private fun finish(why: ExtraStop) {
            ended = true
            main.post { stopped(why) }
        }

        /** Every Camera2 call: block, unless the run ended; a camera that fails ends it (Failed). */
        private fun step(block: () -> Unit) {
            if (ended) return
            try {
                block()
            } catch (failed: CameraAccessException) {
                finish(ExtraStop.Failed)
            }
        }

        /** The camera chosen, its frames' reader made, the camera opened; its permission checked once more on the way. */
        fun open() = step {
            val cameras = context.getSystemService(CameraManager::class.java)
            val chosen = if (cameras != null && context.packageManager.hasSystemFeature(PackageManager.FEATURE_CAMERA_ANY)) {
                choose(cameras)
            } else {
                null
            }
            if (cameras == null || chosen == null) {
                finish(ExtraStop.Missing)
                return@step
            }
            if (context.checkSelfPermission(Manifest.permission.CAMERA) != PackageManager.PERMISSION_GRANTED) {
                finish(ExtraStop.Refused)
                return@step
            }
            val frames = ImageReader.newInstance(chosen.size.width, chosen.size.height, ImageFormat.YUV_420_888, 2)
            reader = frames
            frames.setOnImageAvailableListener({ step { frame(it) } }, camera)
            cameras.openCamera(chosen.id, deviceCallback(), camera)
        }

        /** The back camera, or else the first, that offers a frame size the extra takes; null for none. */
        private fun choose(cameras: CameraManager): Choice? {
            var best: Choice? = null
            for (id in cameras.cameraIdList) {
                val facts = cameras.getCameraCharacteristics(id)
                val sizes = facts.get(CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP)?.getOutputSizes(ImageFormat.YUV_420_888) ?: continue
                val size = smallestFrame(sizes.map { FrameSize(it.width, it.height) }) ?: continue
                val back = facts.get(CameraCharacteristics.LENS_FACING) == CameraMetadata.LENS_FACING_BACK
                if (best == null || (back && !best.back)) best = Choice(id, size, back)
            }
            return best
        }

        private fun deviceCallback() = object : CameraDevice.StateCallback() {
            override fun onOpened(opened: CameraDevice) {
                if (ended) {
                    opened.close()
                    return
                }
                device = opened
                step { configure(opened) }
            }

            override fun onDisconnected(lost: CameraDevice) {
                lost.close()
                step { finish(ExtraStop.Failed) }
            }

            override fun onError(failed: CameraDevice, error: Int) {
                failed.close()
                step { finish(ExtraStop.Failed) }
            }
        }

        /** The capture session: the reader's surface alone, its callbacks on the source's thread. */
        private fun configure(opened: CameraDevice) {
            val frames = reader ?: return
            val outputs = listOf(OutputConfiguration(frames.surface))
            opened.createCaptureSession(SessionConfiguration(SessionConfiguration.SESSION_REGULAR, outputs, { camera.post(it) }, sessionCallback()))
        }

        private fun sessionCallback() = object : CameraCaptureSession.StateCallback() {
            override fun onConfigured(configured: CameraCaptureSession) {
                if (ended) {
                    configured.close()
                    return
                }
                session = configured
                step { stream(configured) }
            }

            override fun onConfigureFailed(failed: CameraCaptureSession) {
                failed.close()
                step { finish(ExtraStop.Failed) }
            }
        }

        /** Frames into the reader, repeatedly. */
        private fun stream(configured: CameraCaptureSession) {
            val opened = device ?: return
            val frames = reader ?: return
            val request = opened.createCaptureRequest(CameraDevice.TEMPLATE_PREVIEW)
            request.addTarget(frames.surface)
            configured.setRepeatingRequest(request.build(), null, camera)
        }

        /** The reader's latest frame: its luminance to the model, the image handed back at once; past the bound it is only handed back. */
        private fun frame(frames: ImageReader) {
            val image = frames.acquireLatestImage() ?: return
            try {
                if (handed == EXTRA_FRAMES) return
                val plane = image.planes[0]
                val luminance = ByteArray(image.width * image.height)
                reduceLuminance(plane.buffer, plane.rowStride, plane.pixelStride, image.width, image.height, luminance)
                handed += 1
                main.post { report(luminance) }
            } finally {
                image.close()
            }
        }

        /** On the source's thread: the session, the device and the reader closed. */
        private fun release() {
            session?.close()
            session = null
            device?.close()
            device = null
            reader?.close()
            reader = null
        }
    }
}
