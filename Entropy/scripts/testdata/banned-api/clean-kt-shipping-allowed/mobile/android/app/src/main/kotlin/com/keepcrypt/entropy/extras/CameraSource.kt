// The camera extra: frames straight to core (M8 E1).
import android.hardware.camera2.CameraAccessException
import android.hardware.camera2.CameraManager
fun step() { try { open() } catch (failed: CameraAccessException) { finish(ExtraStop.Failed) } }
