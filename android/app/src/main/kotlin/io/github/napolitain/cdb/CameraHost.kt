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
import android.text.format.Formatter
import io.github.napolitain.cdb.bridge.Camera
import io.github.napolitain.cdb.bridge.CameraException
import io.github.napolitain.cdb.bridge.Observer
import io.github.napolitain.cdb.bridge.Report
import io.github.napolitain.cdb.bridge.Setting
import java.io.File
import java.io.IOException
import java.util.concurrent.Executors

/** What the screen shows. */
data class State(
    val status: String,
    val message: String = "",
    val connected: Boolean = false,
    /** A request is running. */
    val busy: Boolean = false,
    /** Photos are being taken or copied, which must go on in the background. */
    val working: Boolean = false,
    val tethering: Boolean = false,
    val settings: List<Setting> = emptyList(),
)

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

    @Volatile private var stop = false

    var state = State(context.getString(R.string.no_camera))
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
        val found = usb.deviceList.values.firstOrNull(::isCamera)
        if (askAgain || found != device) asked = false
        device = found
        when {
            found == null -> state = State(context.getString(R.string.no_camera))
            usb.hasPermission(found) -> connect(found)
            asked -> state = State(context.getString(R.string.not_allowed))
            else -> {
                asked = true
                val answer = Intent(ALLOWED).setPackage(context.packageName)
                usb.requestPermission(found, PendingIntent.getBroadcast(context, 0, answer, PendingIntent.FLAG_MUTABLE))
            }
        }
    }

    private fun isCamera(device: UsbDevice) = device.vendorId == SONY &&
        (0 until device.interfaceCount).any { device.getInterface(it).interfaceClass == UsbConstants.USB_CLASS_STILL_IMAGE }

    private fun connect(device: UsbDevice) {
        state = State(context.getString(R.string.connecting), busy = true)
        run {
            // The interface is claimed by the library, not here.
            val opened = usb.openDevice(device) ?: throw IOException("Android could not open the camera")
            connection = opened
            val connected = Camera.connect(opened.fileDescriptor, context.filesDir.path)
            camera = connected
            val problem = Gallery.addAll(context, photos)
            val settings = connected.settings()
            main.post {
                // It can have been unplugged meanwhile.
                if (this.device == device) {
                    val status = context.getString(R.string.connected, connected.model())
                    state = State(status, problem.orEmpty(), connected = true, settings = settings)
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
        main.post {
            state = if (connected) {
                state.copy(message = message, busy = false, working = false, tethering = false)
            } else {
                State(context.getString(R.string.no_camera), message)
            }
        }
    }

    /** Runs a request on the connected camera and reads its settings again afterwards. */
    private fun ask(before: State, request: (Camera) -> String?) {
        if (!state.connected || state.busy) return
        state = before.copy(busy = true)
        run {
            val camera = camera ?: throw IOException(context.getString(R.string.unplugged))
            val message = request(camera)
            val settings = camera.settings()
            main.post {
                state = state.copy(
                    message = message ?: state.message, settings = settings,
                    busy = false, working = false, tethering = false,
                )
            }
        }
    }

    fun refresh() = ask(state) { null }

    fun change(name: String, value: String) = ask(state) { describe(it.change(name, value)) }

    fun undo() = ask(state) { describe(it.undo()) }

    fun shoot() {
        stop = false
        ask(state.copy(message = context.getString(R.string.shooting), working = true)) {
            it.shoot(photos.path, copier)
            null
        }
        WorkService.start(context, state)
    }

    fun tether() {
        stop = false
        ask(state.copy(working = true, tethering = true)) {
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
        state = State(context.getString(R.string.unplugged))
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

    private fun say(message: String) {
        main.post { state = state.copy(message = message) }
    }

    private fun describe(report: Report): String {
        val lines = report.changes.map {
            val problem = it.problem
            if (problem == null) {
                context.getString(R.string.changed, it.name, it.from, it.to)
            } else {
                context.getString(R.string.unchanged, it.name, it.from, problem)
            }
        } + listOfNotNull(report.stopped)
        return lines.ifEmpty { listOf(context.getString(R.string.nothing)) }.joinToString("\n")
    }

    /** Puts photos in the gallery as they arrive. Called on the worker. */
    private val copier = object : Observer {
        override fun changed(report: Report) = say(describe(report))

        override fun ready() = say(context.getString(R.string.tethering))

        override fun saved(path: String, bytes: ULong) {
            val file = File(path)
            try {
                Gallery.add(context, file)
            } catch (problem: IOException) {
                throw CameraException.Failed(problem.message.orEmpty())
            }
            val size = Formatter.formatShortFileSize(context, bytes.toLong())
            say(context.getString(R.string.copied, file.name, size))
        }

        override fun stopped() = stop
    }

    companion object {
        private const val SONY = 0x054C
        private const val ALLOWED = "io.github.napolitain.cdb.ALLOWED"
    }
}
