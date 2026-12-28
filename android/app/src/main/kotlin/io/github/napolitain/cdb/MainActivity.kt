package io.github.napolitain.cdb

import android.Manifest
import android.app.Activity
import android.app.AlertDialog
import android.content.Intent
import android.os.Bundle
import android.view.View
import android.view.ViewGroup
import android.view.WindowInsets
import android.widget.BaseAdapter
import android.widget.Button
import android.widget.EditText
import android.widget.ListView
import android.widget.TextView
import io.github.napolitain.cdb.bridge.Setting

/** Shows the camera's settings and changes them, takes photos and starts tethering. */
class MainActivity : Activity() {
    private val list = Settings()
    private val follow: (State) -> Unit = ::show

    override fun onCreate(saved: Bundle?) {
        super.onCreate(saved)
        setContentView(R.layout.main)
        findViewById<View>(R.id.root).setOnApplyWindowInsetsListener { view, insets ->
            val bars = insets.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout())
            view.setPadding(bars.left, bars.top, bars.right, bars.bottom)
            WindowInsets.CONSUMED
        }
        button(R.id.shoot).setOnClickListener { host.shoot() }
        button(R.id.tether).setOnClickListener { if (host.state.tethering) host.stop() else tether() }
        button(R.id.undo).setOnClickListener { host.undo() }
        button(R.id.refresh).setOnClickListener { host.find(askAgain = true) }
        findViewById<ListView>(R.id.settings).apply {
            adapter = list
            setOnItemClickListener { _, _, position, _ -> choose(list.getItem(position)) }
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

    private fun button(id: Int) = findViewById<Button>(id)

    private fun tether() {
        // Without this, tethering works but its notification stays hidden.
        requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), 0)
        host.tether()
    }

    private fun show(state: State) {
        findViewById<TextView>(R.id.status).text = state.status
        findViewById<TextView>(R.id.message).text = state.message
        // Like on the camera's own display, the settings stay in view.
        findViewById<View>(R.id.root).keepScreenOn = state.connected
        val idle = state.connected && !state.busy
        button(R.id.shoot).isEnabled = idle
        button(R.id.undo).isEnabled = idle
        button(R.id.refresh).isEnabled = !state.busy
        button(R.id.tether).isEnabled = idle || state.tethering
        button(R.id.tether).setText(if (state.tethering) R.string.stop else R.string.tether)
        list.show(state.settings, idle)
    }

    private fun choose(setting: Setting) {
        val dialog = AlertDialog.Builder(this).setTitle(setting.name).setNegativeButton(R.string.cancel, null)
        if (setting.choices.isNotEmpty()) {
            val choices = setting.choices.toTypedArray()
            dialog.setSingleChoiceItems(choices, choices.indexOf(setting.value)) { shown, index ->
                shown.dismiss()
                host.change(setting.name, choices[index])
            }
        } else {
            val input = EditText(this).apply {
                setText(setting.value)
                hint = setting.range
                isSingleLine = true
            }
            dialog.setMessage(setting.range).setView(input).setPositiveButton(R.string.change) { _, _ ->
                host.change(setting.name, input.text.toString().trim())
            }
        }
        dialog.show()
    }

    /** The settings, with those that can be changed now looking different from the others. */
    private inner class Settings : BaseAdapter() {
        private var settings = emptyList<Setting>()
        private var idle = false

        fun show(settings: List<Setting>, idle: Boolean) {
            // Sorting keeps the camera's order for the rest.
            this.settings = settings.sortedBy { FIRST.indexOf(it.name).let { at -> if (at < 0) FIRST.size else at } }
            this.idle = idle
            notifyDataSetChanged()
        }

        override fun getCount() = settings.size

        override fun getItem(position: Int) = settings[position]

        override fun getItemId(position: Int) = position.toLong()

        override fun areAllItemsEnabled() = false

        override fun isEnabled(position: Int) = idle && settings[position].writable

        override fun getView(position: Int, old: View?, parent: ViewGroup): View {
            val view = old ?: layoutInflater.inflate(android.R.layout.simple_list_item_2, parent, false)
            val setting = settings[position]
            val value = if (setting.writable) setting.value else "${setting.value}  (${getString(R.string.locked)})"
            view.findViewById<TextView>(android.R.id.text1).text = setting.name
            view.findViewById<TextView>(android.R.id.text2).text = value
            view.alpha = if (setting.writable) 1f else 0.5f
            return view
        }
    }

    private companion object {
        /** What photographers change most. */
        val FIRST = listOf("mode", "aperture", "shutter-speed", "iso", "exposure-compensation", "focus-mode", "drive", "file-format", "save-to")
    }
}
