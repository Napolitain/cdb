package io.github.napolitain.cdb

import android.graphics.Bitmap
import android.text.format.Formatter
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.scale
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.platform.LocalInspectionMode
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext

/** What the person can do. */
interface Actions {
    fun change(name: String, value: String)
    fun undo()
    fun shoot()
    fun tether()
    fun stop()
    fun askAgain()
    fun open(photo: Photo)

    /** A picture of a photo, or null if there is none. Not called on the main thread. */
    fun picture(photo: Photo, width: Int, height: Int): Bitmap?
}

private const val BRIEF = 4500L

/** Longer, because there is something to decide. */
private const val UNDOABLE = 8000L

/** The whole app. */
@Composable
fun AppScreen(state: State, actions: Actions, modifier: Modifier = Modifier, first: Int = R.string.shoot) {
    var tab by rememberSaveable { mutableStateOf(first) }
    Box(modifier.fillMaxSize().background(LocalLook.current.body)) {
        if (!state.connected) {
            Connect(state.connecting)
        } else {
            Column(Modifier.fillMaxSize()) {
                Box(Modifier.weight(1f)) {
                    if (tab == R.string.shoot) Shoot(state, actions) else SettingsScreen(state, actions)
                }
                Tabs(tab) { tab = it }
            }
        }
        Message(state.notice, actions, Modifier.align(Alignment.TopCenter).padding(top = 58.dp))
    }
}

@Composable
private fun Tabs(tab: Int, onChoose: (Int) -> Unit) {
    val look = LocalLook.current
    Column {
        Spacer(Modifier.fillMaxWidth().height(1.dp).background(look.edge))
        Row {
            for (name in listOf(R.string.shoot, R.string.settings)) {
                val here = name == tab
                Box(Modifier.weight(1f).height(54.dp).clickable(role = Role.Tab) { onChoose(name) }, Alignment.Center) {
                    Words(stringResource(name), color = if (here) look.ink else look.soft, weight = if (here) 700 else 400)
                }
            }
        }
    }
}

/** Says what happened, and offers the way back or out. */
@Composable
private fun Message(notice: Notice?, actions: Actions, modifier: Modifier) {
    val look = LocalLook.current
    var gone by remember(notice) { mutableStateOf(false) }
    // Kept while it slides away.
    var shown by remember { mutableStateOf(notice) }
    if (notice != null) shown = notice
    LaunchedEffect(notice) {
        if (notice?.remedy == null || notice.remedy == Remedy.UNDO) {
            delay(if (notice?.remedy == Remedy.UNDO) UNDOABLE else BRIEF)
            gone = true
        }
    }
    AnimatedVisibility(notice != null && !gone, modifier, slideInVertically { -it } + fadeIn(), slideOutVertically { -it } + fadeOut()) {
        Row(
            Modifier.padding(horizontal = 14.dp).fillMaxWidth().shadow(10.dp, RoundedCornerShape(16.dp))
                .background(look.ink).clickable { gone = true }.heightIn(min = 56.dp)
                .padding(start = 18.dp, end = 6.dp).semantics { liveRegion = LiveRegionMode.Polite },
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Words(shown?.text.orEmpty(), Modifier.weight(1f).padding(vertical = 10.dp), 15.sp, look.body)
            val remedy = shown?.remedy ?: return@Row
            val (name, act) = when (remedy) {
                Remedy.UNDO -> R.string.undo to actions::undo
                Remedy.FOCUS_BY_HAND -> R.string.by_hand to { actions.change("focus-mode", "manual") }
                Remedy.ASK_AGAIN -> R.string.ask_again to actions::askAgain
            }
            Box(
                Modifier.heightIn(min = 48.dp).clip(RoundedCornerShape(12.dp)).clickable(role = Role.Button) {
                    gone = true
                    act()
                }.padding(horizontal = 14.dp),
                Alignment.Center,
            ) { Words(stringResource(name), size = 15.sp, color = look.body, weight = 700) }
        }
    }
}

@Composable
private fun Connect(connecting: Boolean) {
    val look = LocalLook.current
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(28.dp), Arrangement.Center) {
        Spacer(Modifier.height(72.dp))
        Cable(stringResource(R.string.connection), Modifier.fillMaxWidth().aspectRatio(320f / 170f))
        Spacer(Modifier.height(28.dp))
        Words(stringResource(if (connecting) R.string.connecting else R.string.plug_in), size = 31.sp, cut = Cut.WIDE)
        Spacer(Modifier.height(18.dp))
        for ((number, step) in listOf(R.string.step_1, R.string.step_2, R.string.step_3).withIndex()) {
            Row(Modifier.padding(vertical = 6.dp)) {
                Words("${number + 1}", Modifier.width(26.dp), 17.sp, look.red, 700)
                Words(stringResource(step), size = 17.sp, color = look.soft)
            }
        }
    }
}

@Composable
private fun Shoot(state: State, actions: Actions) {
    // Small phones and large fonts scroll instead of losing the shutter button.
    androidx.compose.foundation.layout.BoxWithConstraints(Modifier.fillMaxSize()) {
        val room = maxHeight
        Column(Modifier.verticalScroll(rememberScrollState()).heightIn(min = room), Arrangement.SpaceBetween) {
            Column {
                Header(state)
                LastPhoto(state, actions)
                AnimatedVisibility(state.tethering) { Strip(state.photos.drop(1), actions) }
                Exposure(state, actions)
            }
            Deck(state, actions)
        }
    }
}

@Composable
private fun Header(state: State) {
    val look = LocalLook.current
    val where = when (state.setting("save-to")?.value) {
        "computer" -> R.string.to_phone
        "camera" -> R.string.to_cards
        else -> R.string.to_both
    }
    Row(Modifier.height(54.dp).padding(horizontal = 20.dp), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
        Spacer(Modifier.size(9.dp).background(Color(0xFF2F9E5B), CircleShape))
        Words(state.model.orEmpty(), Modifier.weight(1f), 17.sp, cut = Cut.WIDE, lines = 1)
        Words(stringResource(if (state.tethering) R.string.copying else where), size = 14.sp, color = look.soft, lines = 1)
    }
}

@Composable
private fun picture(photo: Photo, actions: Actions, width: Int, height: Int): Bitmap? {
    if (LocalInspectionMode.current) return actions.picture(photo, width, height)
    return produceState<Bitmap?>(null, photo.uri) {
        value = withContext(Dispatchers.IO) { actions.picture(photo, width, height) }
    }.value
}

@Composable
private fun LastPhoto(state: State, actions: Actions) {
    val photo = state.photos.firstOrNull()
    val dark = remember { Animatable(0f) }
    // The finder goes black for a moment, as when the shutter opens.
    LaunchedEffect(state.working && !state.tethering) {
        if (state.working && !state.tethering) {
            dark.snapTo(1f)
        }
        // Also when the photo is already there, which cuts the first attempt short.
        dark.animateTo(0f, tween(420))
    }
    Box(Modifier.fillMaxWidth().aspectRatio(3f / 2f).background(Color(0xFF050606))) {
        if (photo == null) {
            Words(stringResource(R.string.no_photo), Modifier.align(Alignment.Center), color = Color(0xFFA4ABAD))
        } else {
            val name = stringResource(R.string.last_photo, photo.name)
            picture(photo, actions, 1440, 960)?.let {
                Image(it.asImageBitmap(), null, Modifier.fillMaxSize(), contentScale = ContentScale.Fit)
            }
            Box(Modifier.fillMaxSize().clickable(onClickLabel = stringResource(R.string.gallery)) { actions.open(photo) }.semantics { contentDescription = name })
        }
        val copying = state.working && !state.tethering
        if (photo != null || copying) {
            Row(
                Modifier.align(Alignment.BottomStart).fillMaxWidth()
                    .background(Brush.verticalGradient(listOf(Color.Transparent, Color(0xB0000000))))
                    .padding(start = 20.dp, end = 20.dp, top = 26.dp, bottom = 10.dp),
                Arrangement.SpaceBetween,
            ) {
                Words(if (copying) stringResource(R.string.taking) else photo?.name.orEmpty(), size = 14.sp, color = Color.White, lines = 1)
                if (!copying && photo != null) {
                    Words(Formatter.formatShortFileSize(LocalContext.current, photo.bytes), size = 14.sp, color = Color.White)
                }
            }
        }
        Box(Modifier.fillMaxSize().alpha(dark.value).background(Color.Black))
    }
}

@Composable
private fun Strip(photos: List<Photo>, actions: Actions) {
    val list = rememberLazyListState()
    LaunchedEffect(photos.firstOrNull()?.uri) { list.animateScrollToItem(0) }
    LazyRow(Modifier.fillMaxWidth().padding(top = 4.dp).height(56.dp), list, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
        items(photos, key = { it.uri }) { Small(it, actions, Modifier.animateItem().size(84.dp, 56.dp)) }
    }
}

@Composable
private fun Small(photo: Photo, actions: Actions, modifier: Modifier) {
    Box(modifier.background(Color(0xFF050606)).clickable { actions.open(photo) }.semantics { contentDescription = photo.name }) {
        picture(photo, actions, 384, 256)?.let {
            Image(it.asImageBitmap(), null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
        }
    }
}

private val dials = listOf("aperture", "shutter-speed", "iso", "exposure-compensation")

@Composable
private fun ColumnScope.Exposure(state: State, actions: Actions) {
    val look = LocalLook.current
    var chosen by rememberSaveable { mutableStateOf(dials.first()) }
    Row(Modifier.padding(start = 12.dp, end = 12.dp, top = 14.dp, bottom = 12.dp)) {
        for (name in dials) {
            val setting = state.setting(name)
            val here = name == chosen
            val shape = RoundedCornerShape(14.dp)
            Column(
                Modifier.weight(1f).heightIn(min = 66.dp).clip(shape)
                    .then(if (here) Modifier.background(look.plate).border(1.dp, look.edge, shape) else Modifier)
                    .clickable(role = Role.Tab) { chosen = name }.padding(vertical = 8.dp),
                Arrangement.Center, Alignment.CenterHorizontally,
            ) {
                Words(Names.of(name), size = 13.sp, color = look.soft, lines = 1)
                val value = setting?.let { Names.value(name, it.value) } ?: "–"
                Words(value, size = 22.sp, color = if (setting?.writable == true) look.ink else look.soft, cut = Cut.NARROW, lines = 1)
            }
        }
    }
    val setting = state.setting(chosen)
    if (setting != null && setting.writable && setting.choices.isNotEmpty() && !state.working) {
        androidx.compose.runtime.key(chosen) {
            Dial(setting.choices, setting.value, state.busy, { it.replaceFirstChar(Char::uppercase) }) { actions.change(chosen, it) }
        }
    } else {
        Box(Modifier.fillMaxWidth().height(if (state.tethering) 72.dp else 92.dp).border(1.dp, look.edge).padding(horizontal = 24.dp), Alignment.Center) {
            val why = when {
                state.tethering -> R.string.use_camera
                state.working -> R.string.taking
                setting == null -> R.string.missing
                else -> R.string.locked
            }
            Words(stringResource(why), size = 14.sp, color = look.soft, align = TextAlign.Center)
        }
    }
}

@Composable
private fun Deck(state: State, actions: Actions) {
    val look = LocalLook.current
    Row(Modifier.fillMaxWidth().padding(start = 20.dp, end = 20.dp, top = 22.dp, bottom = 18.dp), verticalAlignment = Alignment.CenterVertically) {
        val photo = state.photos.firstOrNull()
        Side(stringResource(R.string.gallery), photo != null, Modifier.weight(1f), { photo?.let(actions::open) }) {
            Box(Modifier.size(52.dp, 36.dp).clip(RoundedCornerShape(7.dp)).background(Color(0xFF050606))) {
                photo?.let { shown ->
                    picture(shown, actions, 384, 256)?.let {
                        Image(it.asImageBitmap(), null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
                    }
                }
            }
        }
        Shutter(state, actions)
        val usable = !state.busy || state.tethering
        Side(stringResource(R.string.tether), usable, Modifier.weight(1f), { if (state.tethering) actions.stop() else actions.tether() }) {
            Box(Modifier.height(36.dp), Alignment.Center) {
                val at by animateDpAsState(if (state.tethering) 24.dp else 4.dp)
                Box(Modifier.size(52.dp, 32.dp).background(if (state.tethering) look.red else look.edge, CircleShape)) {
                    Spacer(Modifier.offset { IntOffset(at.roundToPx(), 4.dp.roundToPx()) }.size(24.dp).background(look.plate, CircleShape))
                }
            }
        }
    }
}

@Composable
private fun Side(name: String, enabled: Boolean, modifier: Modifier, onClick: () -> Unit, picture: @Composable () -> Unit) {
    Column(
        modifier.clip(RoundedCornerShape(14.dp)).clickable(enabled, role = Role.Button, onClick = onClick)
            .alpha(if (enabled) 1f else .5f).padding(vertical = 8.dp),
        Arrangement.spacedBy(5.dp), Alignment.CenterHorizontally,
    ) {
        picture()
        Words(name, size = 14.sp)
    }
}

@Composable
private fun Shutter(state: State, actions: Actions) {
    val look = LocalLook.current
    val haptics = LocalHapticFeedback.current
    val touch = remember { MutableInteractionSource() }
    val pressed by touch.collectIsPressedAsState()
    val scale by animateFloatAsState(if (pressed) .94f else 1f)
    val name = stringResource(if (state.tethering) R.string.stop_tether else R.string.take)
    val enabled = !state.busy || state.working
    val corner by animateDpAsState(if (state.working) 9.dp else 22.dp)
    val inner by animateDpAsState(if (state.working) 32.dp else 42.dp)
    Box(
        Modifier.size(112.dp).scale(scale)
            .clickable(touch, null, enabled, role = Role.Button) {
                haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                if (state.working) actions.stop() else actions.shoot()
            }
            .clearAndSetSemantics { contentDescription = name },
        Alignment.Center,
    ) {
        Spacer(Modifier.size(108.dp).shadow(8.dp, CircleShape).background(look.plate, CircleShape).border(1.dp, look.edge, CircleShape))
        Spacer(Modifier.size(92.dp).background(Brush.verticalGradient(listOf(look.shine, look.edge)), CircleShape).border(1.dp, look.edge, CircleShape))
        Spacer(Modifier.size(inner).background(look.red, RoundedCornerShape(corner)))
    }
}

/** Draws the picture of the connection screen in the colours of the look. */
@Composable
private fun Cable(name: String, modifier: Modifier) {
    val look = LocalLook.current
    androidx.compose.foundation.Canvas(modifier.semantics { contentDescription = name }) { drawConnection(look) }
}
