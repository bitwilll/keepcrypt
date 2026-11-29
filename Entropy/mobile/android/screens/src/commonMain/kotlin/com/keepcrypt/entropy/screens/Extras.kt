package com.keepcrypt.entropy.screens

import com.keepcrypt.entropy.ffi.Extra

// The camera and microphone extras (docs/mobile-apps.md, "The camera and microphone extras"; M8 Stage
// E1): what each one may take, and where its switch on Device entropy stands. The rules are the model's
// (CeremonyModel, switchExtra and after); the phone's ends are :app's extras/ files, which only hand the
// model raw samples.

/** How many frames one switching on takes at most. */
const val EXTRA_FRAMES = 30

/** A sound chunk: 100 ms of mono PCM16 at 44,100 Hz. */
const val SOUND_RATE = 44_100
const val SOUND_CHUNK_BYTES = SOUND_RATE / 10 * 2

/** How many sound chunks one switching on takes: 2 seconds. */
const val SOUND_CHUNKS = 20

/** A frame's width and height, the smallest and the largest taken. */
private val FRAME_WIDTHS = 320..640
private val FRAME_HEIGHTS = 240..480

/**
 * The two extras the user may switch on, each with core's source for it (uncredited), the samples one
 * switching on takes at most, and the bytes a sample may have (a frame's luminance is a byte a pixel; a
 * sound chunk is one fixed size, so a short read shows).
 */
enum class PhoneExtra(internal val source: Extra, internal val bound: Int, internal val bytes: IntRange) {
    PhoneCamera(Extra.PhoneCamera, EXTRA_FRAMES, FRAME_WIDTHS.first * FRAME_HEIGHTS.first..FRAME_WIDTHS.last * FRAME_HEIGHTS.last),
    PhoneMicrophone(Extra.PhoneMicrophone, SOUND_CHUNKS, SOUND_CHUNK_BYTES..SOUND_CHUNK_BYTES),
}

/** Where an extra's switch stands; every entry to Device entropy starts it at Off. */
enum class ExtraState {
    /** Off, nothing running. */
    Off,

    /** Off, while the phone's own permission prompt is up for it. */
    Asking,

    /** On: its source runs and its samples go into the pool. */
    On,

    /** Its bound was reached: the source stopped itself and what it took is mixed in. */
    Mixed,

    /** Off: the phone did not allow it. Nothing ran. */
    Refused,

    /** Off: the phone has none the app can use. Nothing ran. */
    Missing,
}

/** A frame size a phone offers. */
data class FrameSize(val width: Int, val height: Int)

/**
 * The frame size the camera extra takes of those offered: the smallest by area at or above 320x240 and
 * at or below 640x480, of two with one area the narrower, whatever order they come in; null for none.
 */
fun smallestFrame(offered: List<FrameSize>): FrameSize? = offered
    .filter { it.width in FRAME_WIDTHS && it.height in FRAME_HEIGHTS }
    .minWithOrNull(compareBy({ it.width * it.height }, { it.width }))
