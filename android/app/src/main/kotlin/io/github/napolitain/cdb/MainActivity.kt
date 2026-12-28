package io.github.napolitain.cdb

import android.Manifest
import android.content.ActivityNotFoundException
import android.content.Intent
import android.os.Bundle
import android.view.WindowManager
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier

/** Connects the screens to the camera. */
class MainActivity : ComponentActivity(), Actions {
    private var state by mutableStateOf(State())
    private val follow: (State) -> Unit = {
        state = it
        keepScreenOn(it.connected)
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        setContent {
            Themed {
                Box(Modifier.background(LocalLook.current.body).safeDrawingPadding()) { AppScreen(state, this@MainActivity) }
            }
        }
    }

    override fun onStart() {
        super.onStart()
        host.listen(follow)
        host.find()
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        host.find() // The camera was just connected.
    }

    override fun onStop() {
        host.ignore(follow)
        super.onStop()
    }

    override fun onDestroy() {
        if (isFinishing) host.leave()
        super.onDestroy()
    }

    /** Like on the camera's own display, the settings stay in view. */
    private fun keepScreenOn(on: Boolean) {
        val flag = WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON
        if (on) window.addFlags(flag) else window.clearFlags(flag)
    }

    override fun change(name: String, value: String) = host.change(name, value)

    override fun undo() = host.undo()

    override fun shoot() = host.shoot()

    override fun tether() {
        // Without this, tethering works but its notification stays hidden.
        requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), 0)
        host.tether()
    }

    override fun stop() = host.stop()

    override fun askAgain() = host.find(askAgain = true)

    override fun open(photo: Photo) {
        val view = Intent(Intent.ACTION_VIEW, photo.uri).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        try {
            startActivity(view)
        } catch (_: ActivityNotFoundException) {
            // No app on this phone shows the format. It is still in the gallery.
        }
    }

    override fun picture(photo: Photo, width: Int, height: Int) = Gallery.picture(this, photo, width, height)
}
