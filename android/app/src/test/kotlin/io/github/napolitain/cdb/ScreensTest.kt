package io.github.napolitain.cdb

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.net.Uri
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.platform.LocalInspectionMode
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTextReplacement
import io.github.napolitain.cdb.bridge.Setting
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** Uses every screen, and draws each to build/screens so that people can look at them. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35], qualifiers = "w360dp-h792dp-xxhdpi", application = android.app.Application::class)
class ScreensTest {
    @get:Rule val compose = createComposeRule()

    private val done = mutableListOf<String>()
    private val actions = object : Actions {
        override fun change(name: String, value: String) { done += "$name=$value" }
        override fun undo() { done += "undo" }
        override fun shoot() { done += "shoot" }
        override fun tether() { done += "tether" }
        override fun stop() { done += "stop" }
        override fun askAgain() { done += "ask" }
        override fun open(photo: Photo) { done += "open ${photo.name}" }
        override fun picture(photo: Photo, width: Int, height: Int): Bitmap? =
            File("src/test/sample.jpg").takeIf { it.exists() }?.let { BitmapFactory.decodeFile(it.path) }
    }
    private val state = State(
        model = "ILCE-7RM5",
        settings = listOf(
            Setting("aperture", "4", true, listOf("2.8", "3.2", "3.5", "4", "4.5", "5.0", "5.6"), null),
            Setting("shutter-speed", "1/250", false, listOf("1/250"), null),
            Setting("iso", "auto", true, listOf("auto", "50", "64", "80", "100"), null),
            Setting("exposure-compensation", "0", true, listOf("-0.3", "0", "+0.3"), null),
            Setting("focus-mode", "af-s", true, listOf("manual", "af-s", "af-c"), null),
            Setting("focus-area", "flexible-spot-m", true, listOf("wide", "flexible-spot-m"), null),
            Setting("file-format", "heif", true, listOf("raw", "heif"), null),
            Setting("color-temperature", "5500", true, emptyList(), "2500 to 9900 in steps of 100"),
            Setting("drive", "single", true, listOf("single"), null),
            Setting("save-to", "both", true, listOf("both", "computer"), null),
        ),
        photos = (4127 downTo 4122).map { Photo("DSC0$it.ARW", 128_000_000, Uri.parse("content://photo/$it")) },
    )

    private fun show(state: State, dark: Boolean = false, first: Int = R.string.shoot, file: String) {
        compose.setContent {
            CompositionLocalProvider(LocalInspectionMode provides true) {
                Themed(dark) { AppScreen(state, actions, first = first) }
            }
        }
        draw(file)
    }

    private fun draw(file: String) {
        compose.waitForIdle()
        val target = File("build/screens/$file.png").apply { parentFile?.mkdirs() }
        target.outputStream().use { compose.onRoot().captureToImage().asAndroidBitmap().compress(Bitmap.CompressFormat.PNG, 100, it) }
    }

    @Test
    fun `the shutter button takes a photo`() {
        show(state, file = "shoot")
        compose.onNodeWithContentDescription("Take a photo").performClick()
        compose.onNodeWithText("Tether").performClick()
        compose.onNodeWithText("Gallery").performClick()
        assertEquals(listOf("shoot", "tether", "open DSC04127.ARW"), done)
    }

    @Test
    fun `turning the dial changes the value once`() {
        show(state, file = "dial")
        compose.onNodeWithText("4.5").performClick()
        compose.waitForIdle()
        assertEquals(listOf("aperture=4.5"), done)
    }

    @Test
    fun `a refused value turns the dial back`() {
        val now = mutableStateOf(state)
        compose.setContent { CompositionLocalProvider(LocalInspectionMode provides true) { Themed(false) { AppScreen(now.value, actions) } } }
        compose.onNodeWithText("4.5").performClick()
        compose.waitForIdle()
        compose.onNodeWithText("4.5").assertIsSelected()
        now.value = state.copy(busy = true)
        compose.waitForIdle()
        now.value = state.copy(notice = Notice("Aperture did not change"))
        compose.waitForIdle()
        compose.onNodeWithText("4").assertIsSelected()
        assertEquals(listOf("aperture=4.5"), done)
    }

    @Test
    fun `a value is typed when the camera lists none`() {
        show(state, first = R.string.settings, file = "settings-light")
        compose.onNodeWithText("Color temperature").performClick()
        compose.onNodeWithContentDescription("Color temperature").performTextReplacement(" 6000 ")
        draw("type")
        compose.onNodeWithText("Change").performClick()
        assertEquals(listOf("color-temperature=6000"), done)
    }

    @Test
    fun `new photos enter the strip where they can be seen`() {
        val now = mutableStateOf(state.copy(busy = true, working = true, tethering = true))
        compose.setContent { CompositionLocalProvider(LocalInspectionMode provides true) { Themed(false) { AppScreen(now.value, actions) } } }
        for (number in 4128..4132) {
            now.value = now.value.run { copy(photos = listOf(Photo("DSC0$number.ARW", 1, Uri.parse("content://photo/$number"))) + photos) }
            compose.waitForIdle()
        }
        compose.onNodeWithContentDescription("DSC04131.ARW").assertIsDisplayed()
    }

    @Test
    fun `a photo that arrives at once is not left in the dark`() {
        compose.mainClock.autoAdvance = false
        val now = mutableStateOf(state)
        compose.setContent { CompositionLocalProvider(LocalInspectionMode provides true) { Themed(false) { AppScreen(now.value, actions) } } }
        fun photo() = compose.onRoot().captureToImage().asAndroidBitmap().run { getPixel(width / 2, height / 5) }
        compose.mainClock.advanceTimeBy(1000)
        val before = photo()
        compose.runOnUiThread { now.value = state.copy(busy = true, working = true) }
        compose.waitForIdle()
        repeat(6) { compose.mainClock.advanceTimeByFrame() }
        assertNotEquals(before, photo())
        compose.runOnUiThread { now.value = state }
        compose.waitForIdle()
        compose.mainClock.advanceTimeBy(1000)
        assertEquals(before, photo())
    }

    @Test
    fun `a locked value says why`() {
        show(state, dark = true, file = "shoot-dark")
        compose.onNodeWithText("Shutter").performClick()
        compose.onNodeWithText("The camera decides this right now", substring = true).assertExists()
    }

    @Test
    fun `tethering can be stopped`() {
        show(state.copy(busy = true, working = true, tethering = true), dark = true, file = "tether")
        compose.onNodeWithContentDescription("Stop tethering").performClick()
        assertEquals(listOf("stop"), done)
    }

    @Test
    fun `a change can be undone from its message`() {
        compose.mainClock.autoAdvance = false
        val now = mutableStateOf(state)
        compose.setContent { CompositionLocalProvider(LocalInspectionMode provides true) { Themed(false) { AppScreen(now.value, actions) } } }
        now.value = state.copy(notice = Notice("Aperture f/2.8 → f/4", Remedy.UNDO))
        compose.mainClock.advanceTimeBy(1000)
        draw("undo")
        compose.onNodeWithText("Undo").performClick()
        assertEquals(listOf("undo"), done)
    }

    @Test
    fun `missing focus offers focus by hand`() {
        show(state.copy(notice = Notice("No photo: the camera could not focus. Is the lens cap on?", Remedy.FOCUS_BY_HAND)), file = "focus")
        compose.onNodeWithText("Focus by hand").performClick()
        assertEquals(listOf("focus-mode=manual"), done)
    }

    @Test
    fun `settings are found and changed`() {
        show(state, dark = true, first = R.string.settings, file = "settings")
        compose.onNodeWithContentDescription("Search settings").performTextInput("focus mode")
        compose.onNodeWithText("Focus area").assertDoesNotExist()
        compose.onNodeWithText("AF-S").performClick()
        draw("choose")
        compose.onNodeWithText("Manual").performClick()
        assertEquals(listOf("focus-mode=manual"), done)
    }

    @Test
    fun `without a camera it says what to do`() {
        show(State(), file = "connect")
        compose.onNodeWithText("Plug in your camera").assertExists()
    }
}
