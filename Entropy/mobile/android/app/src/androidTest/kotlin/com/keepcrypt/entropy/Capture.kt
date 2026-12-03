package com.keepcrypt.entropy

import android.app.Activity
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Color
import android.graphics.Rect
import android.os.Bundle
import android.os.ParcelFileDescriptor
import android.os.SystemClock
import android.view.View
import android.view.ViewTreeObserver
import android.view.WindowInsets
import android.view.accessibility.AccessibilityNodeInfo
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.runner.lifecycle.ActivityLifecycleMonitorRegistry
import androidx.test.runner.lifecycle.Stage
import androidx.test.uiautomator.By
import androidx.test.uiautomator.BySelector
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.UiObject2
import androidx.test.uiautomator.Until
import com.keepcrypt.entropy.ffi.WordPage
import com.keepcrypt.entropy.screens.MORE_BELOW
import com.keepcrypt.entropy.screens.MORE_BELOW_TAG
import com.keepcrypt.entropy.screens.Screen
import com.keepcrypt.entropy.screens.faceLabel
import com.keepcrypt.entropy.screens.screenId
import com.keepcrypt.entropy.screens.seedbookText
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.regex.Pattern
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Assert.fail

/**
 * The capture harness's tools (tasks/todo.md, M5 group 6), shared by CaptureTest and ControlTest, and
 * by the other instrumented tests (the launch, the shell, the waits and the offline block).
 * Every capture is the shell's (UiAutomation.executeShellCommand and executeShellCommandRwe run as the
 * shell user, which lacks CAPTURE_BLACKOUT_CONTENT, as adb does; no root) or
 * UiAutomation.takeScreenshot(), read into memory and never written to a file. Values go back to
 * scripts/android-instrument.sh as instrumentation status values (status code 2): kc_probe, the
 * platform probe's facts; kc_pass, a check that passed; kc_region and kc_display, the app window's
 * region for the frame checker.
 */
internal object Capture {
    init {
        // Before any activity of the app is made: the tests read the screens' test tags in-process (Tags; Q84).
        Tags.install()
    }

    /**
     * capture-control's package: the positive control, the same first screen (ControlActivity) and a
     * gate seed's words page (WordsActivity), each with no FLAG_SECURE.
     */
    const val CONTROL_PACKAGE = "com.keepcrypt.entropy.capturecontrol"

    /** capture-control's first screen, the app's First launch. */
    const val CONTROL_FIRST_LAUNCH = "ControlActivity"

    /** capture-control's words page: dice-99-words12's first, drawn by the app's words composable. */
    const val CONTROL_WORDS = "WordsActivity"

    /** A pixel is black when no channel is above this (the frame checker's limit too). */
    private const val BLACK_MAX = 16

    /** The system's own bars, on screen above an app's window on every image (API 36 names its navigation Taskbar). */
    private val BARS = setOf("StatusBar", "Taskbar")

    /**
     * The known colour: the first screen's warning line, Color(0xFFFFD54F), within these distances
     * per channel (scaled thumbnails blend its edges). A full-screen capture of the control must hold
     * KNOWN_MIN such pixels; a recents view KNOWN_MIN_RECENTS.
     */
    private val KNOWN = intArrayOf(0xFF, 0xD5, 0x4F)
    private val KNOWN_TOLERANCE = intArrayOf(40, 40, 48)
    const val KNOWN_MIN = 50
    const val KNOWN_MIN_RECENTS = 10

    /** How long SurfaceFlinger gets to show a drawn frame, or a changed setting, before a capture. */
    const val SETTLE_MS = 1_000L

    private const val REPORT = 2

    val instrumentation get() = InstrumentationRegistry.getInstrumentation()

    fun report(key: String, value: String) {
        val values = Bundle()
        values.putString(key, value)
        instrumentation.sendStatus(REPORT, values)
    }

    fun probe(value: String) = report("kc_probe", value)

    fun pass(value: String) = report("kc_pass", value)

    /** The shell's stdout for command (run without a shell: no pipe or redirection). */
    fun shell(command: String): ByteArray =
        ParcelFileDescriptor.AutoCloseInputStream(instrumentation.uiAutomation.executeShellCommand(command))
            .use { it.readBytes() }

    fun shellText(command: String): String = String(shell(command), Charsets.UTF_8).trim()

    /**
     * The shell's stdout and stderr for command, through executeShellCommandRwe (API 31 and later),
     * whose three descriptors are stdout, stdin and stderr: stdin is closed at once, then stdout is
     * read to its end, then stderr.
     */
    fun shellWithErrors(command: String): Pair<ByteArray, ByteArray> {
        val fds = instrumentation.uiAutomation.executeShellCommandRwe(command)
        fds[1].close()
        val out = ParcelFileDescriptor.AutoCloseInputStream(fds[0]).use { it.readBytes() }
        val err = ParcelFileDescriptor.AutoCloseInputStream(fds[2]).use { it.readBytes() }
        return Pair(out, err)
    }

    private val PNG_SIGNATURE = byteArrayOf(0x89.toByte(), 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A)

    /**
     * The shell's screencap, as a PNG decoded in memory. Run 39289081979 showed the shell's own
     * screencap working (`adb exec-out`, 313,287 bytes) while this one decoded to nothing, and run
     * 39290401362 that it gave 0 bytes, so it runs through shellWithErrors and a failure names what
     * came back: its length and first bytes, where the PNG starts, if at all, and screencap's stderr.
     */
    fun screencap(): Bitmap {
        val (out, err) = shellWithErrors("screencap -p")
        return decodePng(out, err)
    }

    /**
     * A capture of the app's own screen through the shell's screencap: an image, or null when the
     * platform refused the capture. Android 12's SurfaceFlinger gives a caller without
     * CAPTURE_BLACKOUT_CONTENT no image at all while a secure window is shown, instead of blacking the
     * window out (run 39309562117: `adb exec-out screencap -p` gave 0 bytes over the shipping app and
     * 78,608 over capture-control in the same run; lead decision M5-18). A refusal counts only when it
     * is exactly that, no bytes on stdout and none on stderr; anything else must be a PNG. ControlTest,
     * run first, proves the same call returns an image of a screen without FLAG_SECURE.
     */
    fun screencapOrRefused(): Bitmap? {
        val (out, err) = shellWithErrors("screencap -p")
        if (out.isEmpty() && err.isEmpty()) return null
        return decodePng(out, err)
    }

    private fun decodePng(out: ByteArray, err: ByteArray): Bitmap {
        val start = (0..out.size - PNG_SIGNATURE.size).firstOrNull { i ->
            PNG_SIGNATURE.indices.all { out[i + it] == PNG_SIGNATURE[it] }
        }
        val head = out.take(16).joinToString("") { String.format("%02x", it.toInt() and 0xFF) }
        val errors = String(err, Charsets.UTF_8).trim().lines().joinToString(" | ").take(500)
        if (start == null) {
            probe("screencap -p: no PNG in ${out.size} bytes, first $head; stderr ${err.size} bytes: $errors")
            throw AssertionError("screencap -p gave no PNG (the kc_probe line before this has its length and stderr)")
        }
        if (start != 0) probe("screencap -p: $start bytes before the PNG (first $head)")
        val image = BitmapFactory.decodeByteArray(out, start, out.size - start)
        if (image == null) {
            probe(
                "screencap -p: a PNG at $start of ${out.size} bytes that does not decode; stderr ${err.size} bytes: $errors",
            )
            throw AssertionError("screencap -p gave a PNG that does not decode (see the kc_probe line before this)")
        }
        return image
    }

    /** UiAutomation.takeScreenshot(), copied out of a hardware bitmap so its pixels can be read. */
    fun screenshot(): Bitmap =
        screenshotOrRefused() ?: throw AssertionError("UiAutomation.takeScreenshot() gave no image")

    /** UiAutomation.takeScreenshot() of the app's own screen, or null when the platform refused it (M5-18). */
    fun screenshotOrRefused(): Bitmap? {
        val shot = instrumentation.uiAutomation.takeScreenshot() ?: return null
        if (shot.config != Bitmap.Config.HARDWARE) return shot
        return shot.copy(Bitmap.Config.ARGB_8888, false) ?: throw AssertionError("the screenshot could not be copied")
    }

    /** Lit pixels in region of a capture that may have been refused: a refusal shows nothing, so 0. */
    fun litOrRefused(image: Bitmap?, region: Rect): Int = if (image == null) 0 else litPixels(image, region)

    /** Known-colour pixels of a capture that may have been refused: a refusal shows nothing, so 0. */
    fun knownOrRefused(image: Bitmap?): Int = if (image == null) 0 else knownPixels(image)

    /** How a capture of the app's screen came back, for probe lines. */
    fun described(image: Bitmap?): String = if (image == null) "refused (no image)" else "a ${image.width}x${image.height} image"

    /** How many pixels inside region have a channel above BLACK_MAX. */
    fun litPixels(bitmap: Bitmap, region: Rect): Int {
        assertTrue("the region is outside the capture", Rect(0, 0, bitmap.width, bitmap.height).contains(region))
        val row = IntArray(region.width())
        var count = 0
        for (y in region.top until region.bottom) {
            bitmap.getPixels(row, 0, row.size, region.left, y, row.size, 1)
            for (c in row) {
                if (Color.red(c) > BLACK_MAX || Color.green(c) > BLACK_MAX || Color.blue(c) > BLACK_MAX) count++
            }
        }
        return count
    }

    /**
     * For a capture that shows lit pixels over the app's window, a probe line's account of them (run 45041931642,
     * API 34: 106336 lit pixels in takeScreenshot over first_launch, screencap refused, not reproduced in three
     * local runs): the box that holds them, and every window dumpsys window windows lists as on screen, by title,
     * top first. A box and window titles: nothing the app drew.
     */
    fun litAccount(bitmap: Bitmap?, region: Rect): String {
        if (bitmap == null) return "refused"
        var box: Rect? = null
        val row = IntArray(region.width())
        for (y in region.top until region.bottom) {
            bitmap.getPixels(row, 0, row.size, region.left, y, row.size, 1)
            for ((i, c) in row.withIndex()) {
                if (Color.red(c) > BLACK_MAX || Color.green(c) > BLACK_MAX || Color.blue(c) > BLACK_MAX) {
                    val x = region.left + i
                    box = box?.apply { union(x, y) } ?: Rect(x, y, x + 1, y + 1)
                }
            }
        }
        return "lit inside ${box ?: "nothing"}; windows on screen, top first: " + windowsOnScreen().joinToString("; ").ifEmpty { "none read" }
    }

    /**
     * Waits until no window but the system's bars is on screen above the app's (pkg's), before what's captures
     * (M7-18). Runs 45041931642 and 46088135689 (API 34): first_launch's takeScreenshot had 106336 lit pixels
     * inside Rect(32, 64 - 687, 229) with SystemUI's shade window on screen above StatusBar and the app, a posted
     * card over the app, which the capture's count took for the app's pixels. That window is on screen only while
     * the shade or a card shows (kc34 and kc36: off on the home screen, on with the shade open, off once
     * collapsed). So the shade is collapsed once and the windows awaited for 15 s, the wait, the windows and what
     * was posted then named in a probe line; one that stays fails here, named. The captures' own assertions are
     * unchanged. With no window of the app listed, nothing is awaited: checkScreen's own assertion fails that.
     */
    fun awaitNothingOverApp(pkg: String, what: String) {
        val first = windowsOverApp(pkg)
        if (first.isEmpty()) return
        val posted = posted()
        shellText("cmd statusbar collapse")
        val start = SystemClock.uptimeMillis()
        while (windowsOverApp(pkg).isNotEmpty()) {
            if (SystemClock.uptimeMillis() - start > 15_000) {
                throw AssertionError(
                    "a window stayed on screen over $what for 15 s; windows on screen, top first: " +
                        windowsOnScreen().joinToString("; ") + "; posted: " + posted,
                )
            }
            SystemClock.sleep(250)
        }
        probe(
            "$what: on screen over the app: ${first.joinToString("; ")}, gone after " +
                "${SystemClock.uptimeMillis() - start} ms; posted then: $posted",
        )
    }

    /** The on-screen windows above pkg's topmost one, the system's bars left out; none when pkg has no window. */
    private fun windowsOverApp(pkg: String): List<String> {
        val shown = windowsOnScreen()
        val app = shown.indexOfFirst { it.startsWith("$pkg/") }
        if (app < 0) return emptyList()
        return shown.take(app).filterNot { it in BARS || it.startsWith("NavigationBar") }
    }

    /** Each posted record's package and importance (dumpsys notification's record lines). */
    private fun posted(): String {
        val record = Regex("""Record\(\S+ pkg=(\S+) .*? importance=(\d+)""")
        return shellText("dumpsys notification").lines().mapNotNull { record.find(it) }
            .joinToString("; ") { it.groupValues[1] + " (importance " + it.groupValues[2] + ")" }.ifEmpty { "none read" }
    }

    /** The titles of the windows dumpsys window windows marks isOnScreen=true, in its order (top first). */
    fun windowsOnScreen(): List<String> {
        val header = Regex("""^\s*Window #\d+ Window\{\S+ \S+ (.*)\}:\s*$""")
        val shown = ArrayList<String>()
        var title: String? = null
        for (line in shellText("dumpsys window windows").lines()) {
            val h = header.find(line)
            if (h != null) {
                title = h.groupValues[1]
                continue
            }
            val t = title ?: continue
            if (Regex("""(^|\s)isOnScreen=true(\s|$)""").containsMatchIn(line)) {
                shown.add(t)
                title = null
            }
        }
        return shown
    }

    /** How many pixels of the whole capture have the known colour. */
    fun knownPixels(bitmap: Bitmap): Int {
        val row = IntArray(bitmap.width)
        var count = 0
        for (y in 0 until bitmap.height) {
            bitmap.getPixels(row, 0, row.size, 0, y, row.size, 1)
            for (c in row) {
                if (Math.abs(Color.red(c) - KNOWN[0]) <= KNOWN_TOLERANCE[0] &&
                    Math.abs(Color.green(c) - KNOWN[1]) <= KNOWN_TOLERANCE[1] &&
                    Math.abs(Color.blue(c) - KNOWN[2]) <= KNOWN_TOLERANCE[2]
                ) count++
            }
        }
        return count
    }

    /** A new MainActivity in a task of its own, created in this process. */
    fun launch(): MainActivity {
        val intent = Intent(instrumentation.targetContext, MainActivity::class.java)
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TASK)
        return instrumentation.startActivitySync(intent) as MainActivity
    }

    fun finish(activity: Activity) {
        instrumentation.runOnMainSync { activity.finish() }
        waitUntil("the activity is destroyed") { onMain { activity.isDestroyed } }
    }

    /**
     * The drawn-screen proof (positive control (b)), before every capture of the app: the activity
     * reports screen as shown, then a frame is drawn after that report (an OnDrawListener sees it),
     * and SurfaceFlinger gets SETTLE_MS to show it.
     */
    fun proveDrawn(activity: MainActivity, screen: Screen) {
        waitUntil("the activity reports " + screenId(screen)) { onMain { activity.shownScreen == screen } }
        val drawn = CountDownLatch(1)
        val listener = ViewTreeObserver.OnDrawListener { drawn.countDown() }
        instrumentation.runOnMainSync {
            activity.window.decorView.viewTreeObserver.addOnDrawListener(listener)
            activity.window.decorView.invalidate()
        }
        assertTrue("no frame drawn after the screen was reported", drawn.await(10, TimeUnit.SECONDS))
        instrumentation.runOnMainSync { activity.window.decorView.viewTreeObserver.removeOnDrawListener(listener) }
        instrumentation.waitForIdleSync()
        SystemClock.sleep(SETTLE_MS)
    }

    /** The app window's region on the screen, without the system bars (which the system draws). */
    fun region(activity: Activity): Rect {
        val region = Rect()
        instrumentation.runOnMainSync {
            val decor = activity.window.decorView
            val at = IntArray(2)
            decor.getLocationOnScreen(at)
            val bars = decor.rootWindowInsets!!.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout())
            region.set(at[0] + bars.left, at[1] + bars.top, at[0] + decor.width - bars.right, at[1] + decor.height - bars.bottom)
        }
        assertTrue("the app window's region is empty", !region.isEmpty)
        return region
    }

    /** The display's size in pixels, the frame of every capture. */
    fun display(activity: Activity): Rect {
        val bounds = Rect()
        instrumentation.runOnMainSync { bounds.set(activity.windowManager.currentWindowMetrics.bounds) }
        return bounds
    }

    fun assertCaptureSize(bitmap: Bitmap, display: Rect, what: String) {
        assertEquals(what + " width", display.width(), bitmap.width)
        assertEquals(what + " height", display.height(), bitmap.height)
    }

    /**
     * A window of dumpsys window windows: its title, whether its flags (fl=) hold SECURE, whether its
     * owner line (package=) named the package, and whether its flags hold KEEP_SCREEN_ON (LifecycleTest).
     */
    class WindowFacts(val title: String, val secure: Boolean, val byOwner: Boolean, val keepScreenOn: Boolean)

    /**
     * Every window of pkg that dumpsys window windows lists, each block starting at a header
     * "Window #N Window{ID uU TITLE}:". A window is pkg's when its owner line ("mOwnerUid=U
     * showForAllUsers=B package=PKG appop=OP") names the app's uid and package=pkg as whole words, which every window
     * the app adds has whatever its title (a pop-up's or a panel's title names no package), or when
     * its title is pkg, pkg/ACTIVITY or ends in " pkg" (the starting window's "Splash Screen pkg",
     * which the system adds), so another package that starts with pkg is not one.
     */
    fun windows(pkg: String): List<WindowFacts> {
        val header = Regex("""^\s*Window #\d+ Window\{\S+ \S+ (.*)\}:\s*$""")
        val ours = Regex("""(^|\s)""" + Regex.escape(pkg) + """(/\S*)?$""")
        val owner = "package=$pkg"
        // The app's uid: run 39329698964 showed com.android.systemui.ImageWallpaper's own owner line
        // holding package=pkg on API 31, so the line must also name the app's uid to count.
        // Read through the shell, which sees every package: the app cannot look up capture-control's uid itself
        // (package visibility; run 39331183291 gave NameNotFoundException). "package:PKG uid:U" per line.
        val listed = shellText("cmd package list packages -U " + pkg).lines()
            .map { it.trim().split(Regex("""\s+""")) }
            .firstOrNull { it.firstOrNull() == "package:$pkg" }
            ?.firstOrNull { it.startsWith("uid:") }
            ?: throw AssertionError("cmd package list packages -U names no uid for the package")
        val uid = "mOwnerUid=" + listed.removePrefix("uid:")
        val blocks = HashMap<String, ArrayList<String>>()
        val flags = Regex("""(^|\s)fl=(.*)$""")
        val found = ArrayList<WindowFacts>()
        var title: String? = null
        var titled = false
        var owned = false
        var secure = false
        var keepScreenOn = false
        var flagsSeen = false
        var ownerSeen = false
        fun close() {
            val t = title
            if (t != null && (titled || owned)) found.add(WindowFacts(t, secure, owned, keepScreenOn))
        }
        for (line in shellText("dumpsys window windows").lines()) {
            val h = header.find(line)
            if (h != null) {
                close()
                title = h.groupValues[1]
                titled = ours.containsMatchIn(h.groupValues[1])
                owned = false
                secure = false
                keepScreenOn = false
                flagsSeen = false
                ownerSeen = false
                continue
            }
            if (title == null) continue
            val kept = line.trim()
            if (kept.startsWith("mOwnerUid=") || kept.startsWith("mSession=") || kept.startsWith("mAttrs=")) {
                blocks.getOrPut(title) { ArrayList() }.add(kept.take(160))
            }
            // The window's own owner line, WindowState.dump's "mOwnerUid=N showForAllUsers=B package=P ...".
            // Any other line can name the app too (run 39311080988 counted com.android.systemui.ImageWallpaper
            // as the app's from such a line), so only this one counts.
            val trimmed = line.trim()
            // Only the block's first owner line is the window's own: run 39334935255 showed the wallpaper's
            // block (mOwnerUid=10095 package=com.android.systemui) followed later by a second owner line, the
            // wallpaper target's, which is the app's.
            if (!ownerSeen && trimmed.startsWith("mOwnerUid=")) {
                ownerSeen = true
                val words = trimmed.split(Regex("""\s+"""))
                if (words.firstOrNull() == uid && words.contains(owner)) owned = true
            }
            val f = flags.find(line)
            if (!flagsSeen && f != null) {
                flagsSeen = true
                val names = Regex("[A-Z_]+").findAll(f.groupValues[2]).map { it.value }.toList()
                secure = "SECURE" in names
                keepScreenOn = "KEEP_SCREEN_ON" in names
            }
        }
        close()
        for (w in found) if (!w.secure) probe("window block of " + w.title + ": " + (blocks[w.title] ?: emptyList()).joinToString(" | "))
        return found
    }

    /**
     * A node of the app's windows as UiAutomation reads it: its text, its resource name (a Compose test
     * tag, which the tests' own reading gives it: Tags), whether it is marked accessibility-data sensitive, whether it
     * lies on screen and its bounds there, in the display's pixels, and its pane title and content
     * description (U3g; fixed names). No data class: its text is never part of a printed value.
     */
    class NodeFacts(
        val text: String?,
        val resourceName: String?,
        val dataSensitive: Boolean,
        val visible: Boolean,
        val bounds: Rect,
        val paneTitle: String?,
        val contentDescription: String?,
        /** The node's class name (a Compose button reports android.widget.Button by its role). */
        val className: String?,
        /** Whether the node takes a click (a Protected pad's key too, Q79). */
        val clickable: Boolean,
        /**
         * The node itself, which equals the same node read again (AccessibilityNodeInfo's equals: its source
         * and window), so reads of a screen at its column's positions (nodesThrough) are joined node by node.
         */
        val key: AccessibilityNodeInfo,
    )

    /**
     * Every node of pkg's windows, read down from each window's root (UiDevice.getWindowRoots) child by
     * child in this process, so no text on the screen is handed to UI Automator, which logs the selector
     * of every search at debug level, its text included (UiDevice.findObjects: "Retrieving nodes with
     * selector: %s"; By.text's prints TEXT='...'; lead decision M5-68 (e)): the caller compares the texts
     * in-process. A node off screen is read too (UI Automator's own searches pass over one), and a child
     * that cannot be read fails the walk, which would otherwise miss what it draws. Each node is read again from
     * the app first (refresh), as Ui.appNodes reads them, and one the app no longer has is left out with its
     * subtree: the accessibility cache can keep a node's old bounds after a scroll (kc37, local, U3i-b: after
     * showWhole moved the code entry's column 3 px at font scale 2.0, a row of keys still read 3 px short of
     * whole at its old place, where the app had it whole).
     */
    fun nodes(pkg: String): List<NodeFacts> {
        val found = ArrayList<NodeFacts>()
        fun read(node: AccessibilityNodeInfo) {
            if (!node.refresh()) return
            val bounds = Rect()
            node.getBoundsInScreen(bounds)
            found.add(
                NodeFacts(
                    node.text?.toString(),
                    node.viewIdResourceName,
                    node.isAccessibilityDataSensitive,
                    node.isVisibleToUser,
                    bounds,
                    node.paneTitle?.toString(),
                    node.contentDescription?.toString(),
                    node.className?.toString(),
                    node.isClickable,
                    node,
                ),
            )
            for (index in 0 until node.childCount) {
                read(node.getChild(index) ?: throw AssertionError("a node's child could not be read, so the walk would miss it"))
            }
        }
        val roots = UiDevice.getInstance(instrumentation).windowRoots.filter { it.packageName?.toString() == pkg }
        assertTrue("no window of the app to read its nodes from", roots.isNotEmpty())
        for (root in roots) read(root)
        return found
    }

    /**
     * What UI Automator reads of pkg's windows around the node whose resource name is id, for a failure's
     * probe line: each window root of the package, then the chain from that root down to each node with
     * that id, every node as its class's simple name, its resource name, whether it is visible to the user
     * and its pane title (UI Automator's searches pass over the subtree of a node that is not visible). Ids,
     * class names, flags and pane titles only: fixed names, never a node's text. Read in-process.
     */
    fun treeFacts(pkg: String, id: String): String {
        fun facts(node: AccessibilityNodeInfo): String =
            node.className?.toString()?.substringAfterLast('.') + "(" + (node.viewIdResourceName ?: "-") +
                ", visible " + node.isVisibleToUser + (node.paneTitle?.let { ", pane " + it } ?: "") + ")"
        val roots = UiDevice.getInstance(instrumentation).windowRoots.filter { it.packageName?.toString() == pkg }
        val chains = ArrayList<String>()
        fun walk(node: AccessibilityNodeInfo, path: List<String>) {
            val here = path + facts(node)
            if (node.viewIdResourceName == id) chains.add(here.joinToString(" > "))
            for (index in 0 until node.childCount) node.getChild(index)?.let { walk(it, here) }
        }
        for (root in roots) walk(root, emptyList())
        return roots.size.toString() + " window root(s) of " + pkg + ": " + roots.joinToString("; ") { facts(it) } +
            "; nodes with the id " + id + ": " + (chains.joinToString(" | ").ifEmpty { "none" })
    }

    /**
     * The system's view of the windows, for a failure's probe line beside treeFacts: every window
     * UiAutomation reports (type, title, its root's package, active, focused), the window manager's focus
     * lines, the activity manager's resumed activities and the keyguard's lines. System facts only.
     */
    fun windowFacts(): String {
        val windows = instrumentation.uiAutomation.windows.joinToString("; ") {
            "type " + it.type + " '" + it.title + "' " + (it.root?.packageName ?: "-") +
                (if (it.isActive) " active" else "") + (if (it.isFocused) " focused" else "")
        }
        val resumed = shellText("dumpsys activity activities").lines().map { it.trim() }
            .filter { it.startsWith("topResumedActivity") || it.startsWith("ResumedActivity") || it.startsWith("mResumedActivity") }
            .distinct().joinToString("; ")
        val keyguard = shellText("dumpsys window").lines().map { it.trim() }
            .filter { "KeyguardShowing" in it || "mShowingDream" in it || "isKeyguardLocked" in it }
            .distinct().joinToString("; ").take(300)
        return "windows: " + windows.ifEmpty { "none" } + "; focus: " + focus() + "; resumed: " + resumed + "; keyguard: " + keyguard
    }

    /** Every screen's root, by its id (its screen id, as its test tag), and the privacy gate's, which a Protected screen shows first. */
    private val ROOTS: Set<String> = Screen.entries.map { screenId(it) }.toSet() + Ui.PRIVACY_GATE

    /**
     * Every node of pkg's windows (nodes), from the first read whose roots are screen's alone: its root by
     * its id and no other screen's, the privacy gate's included, read again every 100 ms while another
     * shows, for up to 10 s, failing after. The activity reports a screen once it is composed, and UI
     * Automator reads the app's nodes through the platform's accessibility cache, which a read of the app
     * brings up to date: on kc37 (local) the cache read alone still showed the screen before at each of
     * CaptureTest's walk's screens 5 s after the app reported the new one (at readback_done the matched
     * read-back entry, its word's secret node in it), and nodes once showed the screen before after the
     * walk's captures. That entry's nodes judged as readback_done's fail as run 40813152800 (API 31)
     * failed: "a secret's node on the Public screen readback_done". Only the roots are looked at here,
     * never a secret node: the caller judges the read that showed screen, once. A probe line names the
     * roots the first read showed when it showed others (roots are screen ids, no secret).
     */
    fun nodesOf(pkg: String, screen: Screen): List<NodeFacts> {
        val own = listOf(screenId(screen))
        val start = SystemClock.elapsedRealtime()
        var first: List<String>? = null
        var reads = 0
        while (true) {
            val found = nodes(pkg)
            val roots = found.mapNotNull { it.resourceName }.filter { it in ROOTS }
            reads++
            if (first == null) first = roots
            if (roots == own) {
                if (reads > 1) {
                    probe(
                        own.single() + ": UI Automator's tree first showed the roots $first; read $reads, " +
                            "${SystemClock.elapsedRealtime() - start} ms on, showed its own root alone",
                    )
                }
                return found
            }
            if (SystemClock.elapsedRealtime() - start > 10_000) {
                fail("timed out: UI Automator's tree shows the roots $roots, not " + own.single() + "'s alone (first $first)")
            }
            SystemClock.sleep(100)
        }
    }

    /**
     * Every node of pkg's windows (nodesOf) at each position the showing screen's column takes as it is
     * scrolled through (Q85, lead decision M5-84 (a)): back to its top first, then down to its end, so every
     * node the column holds is drawn in view, and read, at one position at least (Compose leaves a node out of
     * view out of the tree). Before each page on, a node the column's bottom edge cuts is shown whole
     * (Ui.showWhole, the least scroll that shows it) and the screen read again, so a page starts where no node
     * is cut and every node is read whole at one position, unless it is taller than the column. A screen whose
     * column does not scroll gives one read. atEach runs right after each read, at its position (CaptureTest's
     * in-process layout read, Layout.read). At each position the "More below" line (Kit.kt's MORE_BELOW, Q85) is
     * there exactly when the column scrolls on from it (assertMoreBelow). The reads, top first; nothing is printed.
     */
    fun nodesThrough(pkg: String, screen: Screen, atEach: () -> Unit = {}): List<List<NodeFacts>> {
        var pages = 0
        while (pages++ < Ui.PAGES && Ui.scrollPage(forward = false)) continue
        val reads = ArrayList<List<NodeFacts>>()
        while (true) {
            val read = nodesOf(pkg, screen)
            reads.add(read)
            atEach()
            assertTrue(screenId(screen) + "'s column was not scrolled through in " + READS + " reads", reads.size < READS)
            val cut = Ui.cutAtTheBottom()
            val more = if (cut != null && Ui.showWhole(cut)) true else Ui.scrollPage(forward = true)
            assertMoreBelow(read, more, screen)
            if (!more) return reads
        }
    }

    /**
     * The "More below" line in read, a position of screen's column (Q85): while the column scrolls on from there
     * (more: the scroll forward, or the least scroll that shows a cut node whole, moved it), one node tagged
     * MORE_BELOW_TAG showing MORE_BELOW, a polite live region (TalkBack reads it as it appears); at the column's
     * end, or on a screen whose column does not scroll, none.
     */
    private fun assertMoreBelow(read: List<NodeFacts>, more: Boolean, screen: Screen) {
        val lines = read.filter { it.resourceName == MORE_BELOW_TAG }
        if (!more) {
            assertTrue(screenId(screen) + ": a \"More below\" line where its column scrolls no further", lines.isEmpty())
            return
        }
        assertEquals(screenId(screen) + ": the \"More below\" lines where its column scrolls on", 1, lines.size)
        assertEquals(screenId(screen) + ": the \"More below\" line's text", MORE_BELOW, lines.single().text)
        assertEquals(
            screenId(screen) + ": the \"More below\" line is not a polite live region",
            View.ACCESSIBILITY_LIVE_REGION_POLITE,
            lines.single().key.liveRegion,
        )
    }

    /** More reads than nodesThrough takes of any screen here. */
    private const val READS = 64

    /**
     * Under an overlay (the privacy cover or the idle warning; tag and title, its test tag and pane title) the
     * screen beneath is out of the accessibility tree (Q80 (a); Screens.kt clears its semantics while either is
     * up): of every node of pkg's windows (nodes, read in-process), the overlay's node is there, its pane title is
     * the only one, no node carries a test tag but the overlay's and the TEST REGISTRY strip's (so none of the
     * screen's: its id, its controls', SECRET_TAG), and no node's text is one of secrets, the screen's secret texts
     * (compared in-process, never printed). The same holds in activity's own merged semantics tree (Tags.merged):
     * Compose's node provider also leaves out each node a later sibling covers, so the overlay over the whole window
     * would hide the screen from the provider's tree even with its semantics in place, and only the merged tree,
     * which keeps covered nodes, shows that the clearing took them away. what names the case in
     * the messages, whose tags are fixed names. The count of nodes read is returned, for the caller's pass line.
     */
    fun assertOverlayAlone(activity: Activity, pkg: String, tag: String, title: String, secrets: Set<String>, what: String): Int {
        val found = nodes(pkg)
        assertTrue("$what: its node is not in the tree", found.any { it.resourceName == tag })
        assertEquals("the pane titles under $what", listOf(title), found.mapNotNull { it.paneTitle }.distinct())
        val beneath = found.mapNotNull { it.resourceName }.filter { !it.startsWith("android:id/") && it != tag && it != STRIP_TAG }
        assertTrue("$what: ${beneath.size} nodes of the screen beneath are in the tree, tagged ${beneath.distinct()}", beneath.isEmpty())
        val shown = found.count { it.text != null && it.text in secrets }
        assertEquals("$what: nodes that show a secret text of the screen beneath (none is printed)", 0, shown)
        val merged = onMain { Tags.merged(activity) }
        assertTrue("$what: its node is not in the merged semantics tree", merged.any { it.tag == tag })
        val kept = merged.mapNotNull { it.tag }.filter { it != tag && it != STRIP_TAG }
        assertTrue("$what: ${kept.size} nodes of the screen beneath are in the merged semantics tree, tagged ${kept.distinct()}", kept.isEmpty())
        val held = merged.count { node -> node.texts.any { it in secrets } }
        assertEquals("$what: merged semantics nodes that hold a secret text of the screen beneath (none is printed)", 0, held)
        return found.size
    }

    /** The TEST REGISTRY strip's test tag (Kit.kt's TestRegistryStrip), which an overlay carries in that build. */
    private const val STRIP_TAG = "test_registry_strip"

    /**
     * The secret texts a words page draws for insert, as WordsScreens.kt draws them: the word, its
     * SeedBook number, and each face's letter and label (a blank face's letter and an empty label are
     * no text). For in-process comparisons alone (CaptureTest's walk, ControlTest's words page): never
     * printed. The word's copy is wiped once read.
     */
    fun wordsPageSecrets(insert: WordPage): Set<String> = buildSet {
        add(wordOf(insert))
        add(seedbookText(insert.seedbook))
        for (n in 1..5) {
            val face = insert.face(n)
            face.letter?.let { add(it.toString()) }
            faceLabel(face.isBlank, face.mirrorPartner != null).takeIf { it.isNotEmpty() }?.let { add(it) }
        }
    }

    /** insert's word as a String, as the screens draw it, its copy wiped once read. */
    fun wordOf(insert: WordPage): String {
        val bytes = insert.word()
        val word = buildString { for (index in 0 until bytes.size) append(Char(bytes[index].toInt() and 0xFF)) }
        bytes.wipe()
        return word
    }

    /**
     * Starts one of capture-control's screens (its first screen unless activity names another) from the
     * shell (am start -W) and lets it draw. Its activities share a task, so the task is cleared first
     * (--activity-clear-task): the one named is then the task's only activity, and the one on screen.
     */
    fun startControl(activity: String = CONTROL_FIRST_LAUNCH) {
        val out = shellText("am start -W --activity-clear-task -n " + CONTROL_PACKAGE + "/" + CONTROL_PACKAGE + "." + activity)
        assertTrue("am start of the capture control did not report Status: ok", out.lines().contains("Status: ok"))
        SystemClock.sleep(2 * SETTLE_MS)
    }

    /**
     * Opens the recents view and proves it is on screen before anything there is captured: the home
     * app (what HOME resolves to, Launcher3's Quickstep on these images, which draws the recents
     * view) must show its overview_panel, the view its own test library waits for. pressRecentApps
     * only reports that the key was sent, and a recents view that never opened would leave the
     * app's black window, or the control's whole screen, to be captured instead of a thumbnail.
     */
    fun openRecents(device: UiDevice) {
        val home = homePackage()
        assertTrue("the recents key was not sent", device.pressRecentApps())
        val shown = device.wait(Until.hasObject(By.res(home, "overview_panel")), 10_000)
        assertTrue("the recents view did not open (no $home:id/overview_panel); " + focus(), shown == true)
        device.waitForIdle()
        SystemClock.sleep(2 * SETTLE_MS)
        probe("recents: $home's overview_panel is shown; " + focus())
    }

    /** The package of the activity HOME resolves to (cmd package resolve-activity --brief). */
    private fun homePackage(): String {
        val out = shellText("cmd package resolve-activity --brief -a android.intent.action.MAIN -c android.intent.category.HOME")
        val component = out.lines().last().trim()
        assertTrue("HOME resolves to no activity: $out", component.contains('/'))
        return component.substringBefore('/')
    }

    /** dumpsys window's focus lines, for the record. */
    private fun focus(): String =
        shellText("dumpsys window").lines().filter { it.contains("mCurrentFocus=") }.joinToString("; ") { it.trim() }

    /**
     * block's value, run with the phone offline as Q57 wants it (airplane mode on, then Wi-Fi off,
     * switched through the shell's cmd as the system's own toggles switch them, and read back from
     * the settings before block runs); then both settings are put back as they were, whatever block
     * did with them (LifecycleTest, CaptureTest and FlowTest, group 15). A block that fails prints a probe line
     * first, with the phone's offline facts and the app's (offlineFacts, appFacts), so a failure says whether the
     * phone was still offline and what the app showed (runs 43771972846 and 43836938055, API 34: a pad's
     * Previous keys gone from the BIP39 entry, and the dice's Done not starting the seed, each with no record of
     * either; a test earlier in each job had turned Wi-Fi on in airplane mode). Since Android 14 (API 34) a phone
     * on which Wi-Fi was turned on in airplane mode remembers it (wifi_apm_state 1) and keeps Wi-Fi on the next
     * time airplane mode comes on, so a test that does so (FlowTest's Wi-Fi on during the dice, LifecycleTest's
     * during a start) would leave every later block a phone that turns Wi-Fi on by itself: the block sets it to 0
     * first, as on a phone where that never happened, and puts it back as it was after (wifiApmState).
     */
    fun <T> whileOffline(block: () -> T): T {
        val airplane = shellText("settings get global airplane_mode_on")
        val wifi = shellText("settings get global wifi_on")
        val apm = wifiApmState()
        probe("before the offline block: airplane_mode_on=$airplane, wifi_on=$wifi, wifi_apm_state=$apm")
        return try {
            shellText("settings put secure $WIFI_APM_STATE 0")
            shellText("cmd connectivity airplane-mode enable")
            shellText("cmd wifi set-wifi-enabled disabled")
            val end = SystemClock.elapsedRealtime() + 30_000
            while (!(globalSetting("airplane_mode_on") == "1" && globalSetting("wifi_on") in listOf("0", "3"))) {
                if (SystemClock.elapsedRealtime() > end) fail("timed out: the phone going offline")
                SystemClock.sleep(100)
            }
            try {
                block()
            } catch (failure: Throwable) {
                probe("the offline block failed: " + offlineFacts() + "; " + appFacts())
                throw failure
            }
        } finally {
            shellText("cmd connectivity airplane-mode " + (if (airplane == "1") "enable" else "disable"))
            shellText("cmd wifi set-wifi-enabled " + (if (wifi == "0" || wifi == "3") "disabled" else "enabled"))
            restoreWifiApmState(apm)
        }
    }

    /** The secure setting in which Android 14 and later remember that Wi-Fi was turned on in airplane mode. */
    const val WIFI_APM_STATE = "wifi_apm_state"

    /** wifi_apm_state as the shell reads it: "null" when the phone has none. */
    fun wifiApmState(): String = shellText("settings get secure $WIFI_APM_STATE")

    /** wifi_apm_state put back to saved, wifiApmState's reading of it: deleted when there was none. */
    fun restoreWifiApmState(saved: String) {
        shellText(if (saved == "null") "settings delete secure $WIFI_APM_STATE" else "settings put secure $WIFI_APM_STATE $saved")
    }

    /** A global setting as the shell reads it. */
    fun globalSetting(name: String): String = shellText("settings get global " + name)

    /**
     * The phone's offline facts as the system holds them now, for a failure's probe line: the two global settings the
     * app's offline rule reads (airplane_mode_on, wifi_on); the secure setting in which Android remembers that Wi-Fi
     * was turned on in airplane mode (wifi_apm_state, "null" on an image without it); and the last WIFI_HISTORY lines
     * of dumpsys wifi that name a Wi-Fi toggle or airplane mode, which say who switched Wi-Fi and when. System facts
     * only: packages, states and times.
     */
    fun offlineFacts(): String {
        val history = shellText("dumpsys wifi").lines().map { it.trim().take(WIFI_LINE) }
            .filter { line -> WIFI_WORDS.any { line.contains(it, ignoreCase = true) } }
            .takeLast(WIFI_HISTORY)
        return "airplane_mode_on=" + globalSetting("airplane_mode_on") + ", wifi_on=" + globalSetting("wifi_on") +
            ", wifi_apm_state=" + wifiApmState() +
            "; dumpsys wifi: " + history.joinToString(" | ").ifEmpty { "no toggle line" }
    }

    /** offlineFacts' words of a Wi-Fi toggle or airplane mode in dumpsys wifi, its count of such lines, and its cut of each. */
    private val WIFI_WORDS = listOf("setWifiEnabled", "airplane", "apm")
    private const val WIFI_HISTORY = 12
    private const val WIFI_LINE = 200

    /**
     * What a MainActivity's model holds, for a failure's probe line: the activity's stage (the first of resumed,
     * paused, started and stopped that holds one), its screen, page, whether the privacy gate and an overlay are up,
     * its notice, and what it read of airplane mode and Wi-Fi. Stage and enum names, a number and flags: no secret.
     */
    fun appFacts(): String = onMain {
        val monitor = ActivityLifecycleMonitorRegistry.getInstance()
        val found = listOf(Stage.RESUMED, Stage.PAUSED, Stage.STARTED, Stage.STOPPED).firstNotNullOfOrNull { stage ->
            monitor.getActivitiesInStage(stage).filterIsInstance<MainActivity>().firstOrNull()?.let { stage to it }
        }
        if (found == null) {
            "the app: no MainActivity resumed, paused, started or stopped"
        } else {
            val state = found.second.model.state.value
            "the app: " + found.first + ", screen " + state.screen + ", page " + state.page + ", gate " + state.gate +
                ", overlay " + state.overlay + ", notice " + state.notice + ", airplane mode " + state.airplaneMode +
                ", Wi-Fi off " + state.wifiOff
        }
    }

    /** The system's permission prompt: the permission controller's window (AOSP's on these images, Google's elsewhere). */
    val PERMISSION_PROMPT: BySelector = By.pkg(Pattern.compile("com[.](google[.])?android[.]permissioncontroller"))

    /**
     * The permission prompt's "Don't allow": the first prompt's permission_deny_button, or a later prompt's, which
     * Android names permission_deny_and_dont_ask_again_button (ScanRefusedTest's second denial, run 41275381593).
     */
    /** The permission controller, which shows the prompt. */
    private val PROMPT_PACKAGE: Pattern = Pattern.compile("com[.](google[.])?android[.]permissioncontroller")

    val PROMPT_DENY: BySelector =
        By.res(Pattern.compile("com[.](google[.])?android[.]permissioncontroller:id/permission_deny(_and_dont_ask_again)?_button"))

    /**
     * The permission prompt's "Don't allow", within 10 s: the prompt scrolled where it lies below the screen (the
     * test-registry app's name at font scale 2.0 on a 320 dp screen, kc36: three runs of three), by its scrollable's
     * accessibility action, as denyPrompt presses.
     */
    fun promptDeny(device: UiDevice): UiObject2? {
        val deadline = SystemClock.uptimeMillis() + 10_000
        while (SystemClock.uptimeMillis() < deadline) {
            val deny = device.wait(Until.findObject(PROMPT_DENY), 1_000)
            if (deny != null) return deny
            device.findObject(By.pkg(PROMPT_PACKAGE).scrollable(true))?.accessibilityNodeInfo?.performAction(AccessibilityNodeInfo.ACTION_SCROLL_FORWARD)
        }
        return null
    }

    /**
     * Presses the permission prompt's "Don't allow" (deny, found by PROMPT_DENY) once, then waits up to
     * 10 s for the prompt to go. The press is the button's accessibility click, as TalkBack presses
     * it, not a touch at its centre: the permission controller's prompt (GrantPermissionsActivity, read
     * in kc37's aml_370546220) drops every touch until its enter animation has completed, which nothing
     * outside its process reports, and it shows its window empty, then its request, so its buttons'
     * first bounds lie where the empty window stood (kc37: 401 px lower, off the screen). A touch on a
     * button found after UI Automator's idle wait can still come too soon on a slow emulator, and the
     * prompt then stays up with no answer: most likely run 39783747240's failure (API 36: no refusal
     * reached the scan screen), but inferred, not reproduced (kc37 never lost the old touch), with no
     * logcat kept, AOSP's API 36 controller not read and an app-side loss of the refusal not ruled out.
     * The click goes to the button's own click handler, which answers as soon as the button is shown,
     * since the prompt shows it only with its request. A press the button does not take, or a prompt
     * still up, fails here, so a refusal that never comes after the prompt went is the app's, and a
     * repeat of that failure names its half.
     */
    fun denyPrompt(device: UiDevice, deny: UiObject2) {
        val pressed = deny.accessibilityNodeInfo.performAction(AccessibilityNodeInfo.ACTION_CLICK)
        assertTrue("the prompt's Don't allow did not take the press", pressed)
        assertTrue("the prompt stayed up after Don't allow", device.wait(Until.gone(PERMISSION_PROMPT), 10_000) == true)
    }

    /**
     * What dumpsys package says of one of pkg's permissions, read in pkg's own block ("Package [pkg]"
     * to the next package or section): whether it is among the requested permissions, whether a line
     * grants it ("PERMISSION: granted=true", a runtime permission's state line), and those state lines.
     */
    class PermissionFacts(val requested: Boolean, val granted: Boolean, val state: String)

    fun permission(pkg: String, permission: String): PermissionFacts {
        val lines = shellText("dumpsys package " + pkg).lines()
        val start = lines.indexOfFirst { it.trim().startsWith("Package [" + pkg + "]") }
        if (start < 0) throw AssertionError("dumpsys package lists no block for " + pkg)
        val block = lines.drop(start + 1)
            .takeWhile { !it.trim().startsWith("Package [") && (it.isBlank() || it[0].isWhitespace()) }
            .map { it.trim() }
        val requested = block.any { it == permission || it.startsWith(permission + ",") || it.startsWith(permission + " ") }
        val state = block.filter { it.startsWith(permission + ": granted=") }
        val granted = state.any { it.startsWith(permission + ": granted=true") }
        return PermissionFacts(requested, granted, state.joinToString(" | ").ifEmpty { "no state line" })
    }

    /** block's value, computed on the main thread. */
    @Suppress("UNCHECKED_CAST")
    fun <T> onMain(block: () -> T): T {
        var result: T? = null
        instrumentation.runOnMainSync { result = block() }
        return result as T
    }

    /** Waits up to seconds (10 unless given) for condition, checked every 100 ms. */
    fun waitUntil(what: String, seconds: Int = 10, condition: () -> Boolean) {
        val end = SystemClock.elapsedRealtime() + seconds * 1_000L
        while (!condition()) {
            if (SystemClock.elapsedRealtime() > end) fail("timed out: " + what)
            SystemClock.sleep(100)
        }
    }
}
