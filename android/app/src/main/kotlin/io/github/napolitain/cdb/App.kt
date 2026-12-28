package io.github.napolitain.cdb

import android.app.Application
import android.content.Context

/** Holds what the screen and the service share. */
class App : Application() {
    /** The camera. Used on the main thread only. */
    val host by lazy { CameraHost(this) }
}

/** The camera of this app. */
val Context.host: CameraHost get() = (applicationContext as App).host
