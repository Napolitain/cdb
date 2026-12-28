package io.github.napolitain.cdb

import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.hardware.usb.UsbConstants
import android.hardware.usb.UsbDevice
import android.hardware.usb.UsbDeviceConnection
import android.hardware.usb.UsbManager
import android.os.Handler
import android.os.Looper
import io.github.napolitain.cdb.bridge.Camera
import io.github.napolitain.cdb.bridge.CameraException
import io.github.napolitain.cdb.bridge.Observer
import io.github.napolitain.cdb.bridge.Report
import io.github.napolitain.cdb.bridge.Setting
import java.io.File
import java.io.IOException
import java.util.concurrent.Executors

/** What a message offers to do about itself. */
enum class Remedy { UNDO, FOCUS_BY_HAND, ASK_AGAIN }

/** A message to the person. A new one is shown even if it says the same. */
class Notice(val text: String, val remedy: Remedy? = null)

/** What the screen shows. */
data class State(
    /** Model of the connected camera. */
    val model: String? = null,
    val connecting: Boolean = false,
    /** A request is running. */
    val busy: Boolean = false,
    /** Photos are being taken or copied, which must go on in the background. */
    val working: Boolean = false,
    val tethering: Boolean = false,
    val settings: List<Setting> = emptyList(),
    /** Photos from this camera, newest first. */
    val photos: List<Photo> = emptyList(),
    val notice: Notice? = null,
) {
    val connected get() = model != null

    /** The setting, if this camera has it. */
    fun setting(name: String) = settings.firstOrNull { it.name == name }
}

/**
 * The one connected camera, shared by the screen and the service. Requests to it run one after
 * the other on a thread of their own. Everything else happens on the main thread.
 */
class CameraHost(private val context: Context) {
    private val usb = context.getSystemService(UsbManager::class.java)
    private val main = Handler(Looper.getMainLooper())
    private val worker = Executors.newSingleThreadExecutor()
    private val photos = File(context.filesDir, "photos")
    private val listeners = mutableSetOf<(State) -> Unit>()

    // Used on the worker only.
    private var camera: Camera? = null
    private var connection: UsbDeviceConnection? = null

    // Used on the main thread only.
    private var device: UsbDevice? = null
    private var asked = false
    private var next: Pair<String, String>? = null

    @Volatile private var stop = false

    var state = State()
        private set(value) {
            field = value
            listeners.toList().forEach { it(value) }
        }

    init {
        val events = object : BroadcastReceiver() {
            override fun onReceive(context: Context, intent: Intent) {
                val about = intent.getParcelableExtra(UsbManager.EXTRA_DEVICE, UsbDevice::class.java)
                when (intent.action) {
                    ALLOWED -> find()
                    UsbManager.ACTION_USB_DEVICE_DETACHED -> if (about != null && about == device) disconnect()
                }
            }
        }
        val filter = IntentFilter(ALLOWED).apply { addAction(UsbManager.ACTION_USB_DEVICE_DETACHED) }
        context.registerReceiver(events, filter, Context.RECEIVER_NOT_EXPORTED)
    }

    fun listen(listener: (State) -> Unit) {
        listeners += listener
        listener(state)
    }

    fun ignore(listener: (State) -> Unit) {
        listeners -= listener
    }

    /** Connects to the camera if there is one, asking the person for access once. */
    fun find(askAgain: Boolean = false) {
        if (state.busy) return
        if (state.connected) return refresh()
        if (BuildConfig.SIMULATED) return connect(null)
        val found = usb.deviceList.values.firstOrNull(::isCamera)
        if (askAgain || found != device) asked = false
        device = found
        when {
            found == null -> state = State(photos = state.photos)
            usb.hasPermission(found) -> connect(found)
            asked -> say(Notice(context.getString(R.string.not_allowed), Remedy.ASK_AGAIN))
            else -> {
                asked = true
                val answer = Intent(ALLOWED).setPackage(context.packageName)
                usb.requestPermission(found, PendingIntent.getBroadcast(context, 0, answer, PendingIntent.FLAG_MUTABLE))
            }
        }
    }

    private fun isCamera(device: UsbDevice) = device.vendorId == SONY &&
        (0 until device.interfaceCount).any { device.getInterface(it).interfaceClass == UsbConstants.USB_CLASS_STILL_IMAGE }

    /** Connects to the camera. Only the simulated one is no USB device. */
    private fun connect(device: UsbDevice?) {
        state = State(connecting = true, busy = true, photos = state.photos)
        run {
            // The interface is claimed by the library, not here.
            connection = device?.let {
                usb.openDevice(it) ?: throw IOException("Android could not open the camera")
            }
            val connected = Camera.connect(connection?.fileDescriptor ?: NO_DESCRIPTOR, context.filesDir.path)
            camera = connected
            val problem = Gallery.addAll(context, photos)
            val settings = connected.settings()
            val newest = Gallery.newest(context, SHOWN)
            main.post {
                // It can have been unplugged meanwhile.
                if (this.device == device) {
                    val notice = problem?.let { Notice(it) }
                    state = State(connected.model(), settings = settings, photos = newest, notice = notice)
                }
            }
        }
    }

    /** Runs a request on the worker, and shows what went wrong. */
    private fun run(request: () -> Unit) = worker.execute {
        try {
            request()
        } catch (problem: CameraException) {
            fail(problem)
        } catch (problem: IOException) {
            fail(problem)
        }
    }

    private fun fail(problem: Exception) {
        val connected = camera != null
        if (!connected) release()
        val message = problem.message.orEmpty()
        val focus = message.contains(NO_FOCUS)
        val notice = if (focus) Notice(context.getString(R.string.no_focus), Remedy.FOCUS_BY_HAND) else Notice(message)
        main.post {
            next = null
            state = if (connected) {
                state.copy(notice = notice, busy = false, working = false, tethering = false)
            } else {
                State(photos = state.photos, notice = notice)
            }
        }
    }

    /** Runs a request on the connected camera and reads its settings again afterwards. */
    private fun ask(before: State, request: (Camera) -> Notice?) {
        if (!state.connected || state.busy) return
        state = before.copy(busy = true)
        run {
            val camera = camera ?: throw IOException(context.getString(R.string.unplugged))
            val notice = request(camera)
            val settings = camera.settings()
            main.post {
                state = state.copy(
                    notice = notice ?: state.notice, settings = settings,
                    busy = false, working = false, tethering = false,
                )
                next?.let { (name, value) -> change(name, value) }
            }
        }
    }

    fun refresh() = ask(state) { null }

    /** Changes a setting. While another request runs, only the last wish is remembered. */
    fun change(name: String, value: String) {
        next = if (state.busy && !state.working) name to value else null
        ask(state) { describe(it.change(name, value), Remedy.UNDO) }
    }

    fun undo() = ask(state) { describe(it.undo(), null) }

    fun shoot() {
        stop = false
        ask(state.copy(notice = null, working = true)) {
            it.shoot(photos.path, copier)
            null
        }
        WorkService.start(context, state)
    }

    fun tether() {
        stop = false
        ask(state.copy(notice = null, working = true, tethering = true)) {
            it.tether(photos.path, copier)
            null
        }
        WorkService.start(context, state)
    }

    /** Ends tethering, or a Pixel Shift burst. */
    fun stop() {
        stop = true
    }

    /** Lets others use the camera, unless photos are still being copied. */
    fun leave() {
        if (!state.working) disconnect()
    }

    private fun disconnect() {
        stop = true
        device = null
        next = null
        state = State(photos = state.photos)
        worker.execute { release() }
    }

    private fun release() {
        try {
            camera?.disconnect()
        } catch (_: CameraException) {
            // It is gone already.
        }
        camera?.close()
        camera = null
        connection?.close()
        connection = null
    }

    private fun say(notice: Notice) {
        main.post { state = state.copy(notice = notice) }
    }

    /** Says what changed, if anything did. */
    private fun describe(report: Report, remedy: Remedy?): Notice? {
        val problem = report.stopped ?: report.changes.firstNotNullOfOrNull { change ->
            change.problem?.let { context.getString(R.string.unchanged, Names.of(change.name), it) }
        }
        if (problem != null) return Notice(problem)
        if (report.changes.isEmpty()) return null
        val lines = report.changes.map {
            val (from, to) = Names.value(it.name, it.from) to Names.value(it.name, it.to)
            context.getString(R.string.changed, Names.of(it.name), from, to)
        }
        return Notice(lines.joinToString("\n"), remedy)
    }

    /** Puts photos in the gallery as they arrive. Called on the worker. */
    private val copier = object : Observer {
        override fun changed(report: Report) {
            describe(report, null)?.let(::say)
        }

        override fun ready() = Unit

        override fun saved(path: String, bytes: ULong) {
            val photo = try {
                Gallery.add(context, File(path))
            } catch (problem: IOException) {
                throw CameraException.Failed(problem.message.orEmpty())
            }
            main.post { state = state.copy(photos = (listOf(photo) + state.photos).take(SHOWN)) }
        }

        override fun stopped() = stop
    }

    companion object {
        private const val SONY = 0x054C
        private const val SHOWN = 24
        private const val NO_DESCRIPTOR = -1

        /** Part of the library's message when autofocus finds nothing. */
        private const val NO_FOCUS = "could not focus"
        private const val ALLOWED = "io.github.napolitain.cdb.ALLOWED"
    }
}
