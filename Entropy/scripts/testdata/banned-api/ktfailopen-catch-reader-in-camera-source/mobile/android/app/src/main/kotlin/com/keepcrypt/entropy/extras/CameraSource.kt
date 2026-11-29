import com.google.zxing.ReaderException
fun step() { try { read() } catch (none: ReaderException) { skip() } }
