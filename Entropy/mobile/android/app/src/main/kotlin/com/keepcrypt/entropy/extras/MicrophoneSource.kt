package com.keepcrypt.entropy.extras

import android.Manifest
import android.content.Context
import android.content.pm.PackageManager
import android.media.AudioFormat
import android.media.AudioManager
import android.media.AudioRecord
import android.media.MediaRecorder
import android.os.Handler
import android.os.Looper
import com.keepcrypt.entropy.screens.ExtraSource
import com.keepcrypt.entropy.screens.ExtraStop
import com.keepcrypt.entropy.screens.SOUND_CHUNKS
import com.keepcrypt.entropy.screens.SOUND_CHUNK_BYTES
import com.keepcrypt.entropy.screens.SOUND_RATE
import kotlin.concurrent.Volatile

/**
 * The Android end of the microphone extra's seam (M8 Stage E1; docs/mobile-apps.md, "The camera and
 * microphone extras"): AudioRecord's raw mono PCM16 at 44,100 Hz, unprocessed where the phone supports
 * it (AudioSource UNPROCESSED, else MIC), in SOUND_CHUNKS chunks of SOUND_CHUNK_BYTES, 2 seconds, each
 * reported on the main thread (a phone with no microphone is Missing); the model mixes it into the pool with no credit and zeroes it. Nothing is
 * recorded to a file, logged or kept.
 *
 * Each run has a thread of its own, which reads, stops and releases its AudioRecord and then ends. An
 * AudioRecord that does not open or start, or a read that gives an error or less than a whole chunk,
 * ends the run (Failed), which halts the session. stop ends the run: a chunk being read then is zeroed,
 * and one already on its way is the model's to drop.
 */
internal class PhoneMicrophone(private val context: Context) : ExtraSource {
    private val main = Handler(Looper.getMainLooper())

    /** The run going on, from start until stop. Main thread only. */
    private var run: Run? = null

    override fun allowed(): Boolean = context.checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED

    override fun start(report: (sample: ByteArray) -> Unit, stopped: (why: ExtraStop) -> Unit) {
        stop()
        val started = Run(report, stopped)
        run = started
        Thread({ started.listen() }, "microphone extra").start()
    }

    override fun stop() {
        val current = run ?: return
        run = null
        current.ended = true
    }

    /** One run, on its own thread; ended is set by stop, on the main thread. */
    private inner class Run(private val report: (ByteArray) -> Unit, private val stopped: (ExtraStop) -> Unit) {
        @Volatile
        var ended = false

        private fun finish(why: ExtraStop) {
            main.post { stopped(why) }
        }

        /** The whole run: the record opened, read chunk by chunk, stopped and released. */
        fun listen() {
            if (!context.packageManager.hasSystemFeature(PackageManager.FEATURE_MICROPHONE)) {
                finish(ExtraStop.Missing)
                return
            }
            if (context.checkSelfPermission(Manifest.permission.RECORD_AUDIO) != PackageManager.PERMISSION_GRANTED) {
                finish(ExtraStop.Refused)
                return
            }
            val smallest = AudioRecord.getMinBufferSize(SOUND_RATE, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT)
            if (smallest <= 0) {
                finish(ExtraStop.Failed)
                return
            }
            val record = AudioRecord(
                audioSource(),
                SOUND_RATE,
                AudioFormat.CHANNEL_IN_MONO,
                AudioFormat.ENCODING_PCM_16BIT,
                maxOf(smallest, 4 * SOUND_CHUNK_BYTES),
            )
            if (record.state == AudioRecord.STATE_INITIALIZED) {
                record.startRecording()
                if (record.recordingState == AudioRecord.RECORDSTATE_RECORDING) read(record) else finish(ExtraStop.Failed)
                record.stop()
            } else {
                finish(ExtraStop.Failed)
            }
            record.release()
        }

        /** Chunk after chunk to the model, until the bound, stop or a read that is not a whole chunk. */
        private fun read(record: AudioRecord) {
            var handed = 0
            while (!ended && handed < SOUND_CHUNKS) {
                val chunk = ByteArray(SOUND_CHUNK_BYTES)
                val count = record.read(chunk, 0, chunk.size, AudioRecord.READ_BLOCKING)
                if (count != chunk.size || ended) {
                    chunk.fill(0)
                    if (!ended) finish(ExtraStop.Failed)
                    return
                }
                handed += 1
                main.post { report(chunk) }
            }
        }

        private fun audioSource(): Int {
            val audio = context.getSystemService(AudioManager::class.java)
            val unprocessed = audio != null && audio.getProperty(AudioManager.PROPERTY_SUPPORT_AUDIO_SOURCE_UNPROCESSED) == "true"
            return if (unprocessed) MediaRecorder.AudioSource.UNPROCESSED else MediaRecorder.AudioSource.MIC
        }
    }
}
