package io.github.napolitain.cdb

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.rememberTextFieldState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import io.github.napolitain.cdb.bridge.Setting

/** Every setting of the camera, in groups, with a search. */
@Composable
fun SettingsScreen(state: State, actions: Actions) {
    val look = LocalLook.current
    val search = rememberTextFieldState()
    val query = search.text.toString()
    var open by rememberSaveable { mutableStateOf<String?>(null) }
    val groups = remember(state.settings, query) { grouped(state.settings, query) }
    Box(Modifier.fillMaxSize()) {
        Column {
            Row(Modifier.height(54.dp).padding(horizontal = 20.dp), verticalAlignment = Alignment.CenterVertically) {
                Words(stringResource(R.string.settings), Modifier.weight(1f).semantics { heading() }, 17.sp, cut = Cut.WIDE)
                Words(stringResource(R.string.on_camera, state.settings.size), size = 14.sp, color = look.soft)
            }
            Field(search, stringResource(R.string.search), Modifier.padding(horizontal = 16.dp))
            LazyColumn(contentPadding = PaddingValues(start = 16.dp, end = 16.dp, bottom = 20.dp), modifier = Modifier.imePadding()) {
                if (groups.isEmpty()) item { Words(stringResource(R.string.no_match), Modifier.padding(20.dp), color = look.soft) }
                for ((title, settings) in groups) {
                    item(title) { Words(title, Modifier.padding(start = 4.dp, top = 20.dp, bottom = 7.dp).semantics { heading() }, 15.sp, look.soft, 600) }
                    itemsIndexed(settings, { _, setting -> setting.name }) { index, setting ->
                        Entry(setting, index == 0, index == settings.lastIndex, !state.busy) { open = setting.name }
                    }
                }
            }
        }
        val setting = open?.let(state::setting)
        if (setting != null) {
            Sheet(setting, { open = null }) {
                open = null
                actions.change(setting.name, it)
            }
        }
    }
}

/** Settings that match the search, by group. */
fun grouped(settings: List<Setting>, query: String): List<Pair<String, List<Setting>>> {
    val wanted = query.trim().lowercase().split(' ').filter { it.isNotEmpty() }
    val found = settings.filter { setting ->
        val text = "${Names.group(setting.name)} ${Names.of(setting.name)} ${setting.name}".lowercase()
        wanted.all(text::contains)
    }
    val byGroup = found.groupBy { Names.group(it.name) }
    return Names.order.mapNotNull { title -> byGroup[title]?.let { found -> title to found.sortedBy { Names.place(it.name) } } }
}

@Composable
private fun Entry(setting: Setting, first: Boolean, last: Boolean, idle: Boolean, onOpen: () -> Unit) {
    val look = LocalLook.current
    val (top, bottom) = (if (first) 18.dp else 0.dp) to (if (last) 18.dp else 0.dp)
    Column(Modifier.clip(RoundedCornerShape(top, top, bottom, bottom)).background(look.plate)) {
        if (!first) Spacer(Modifier.fillMaxWidth().height(1.dp).background(look.edge))
        Row(
            Modifier.fillMaxWidth().clickable(setting.writable && idle, role = Role.Button, onClick = onOpen)
                .alpha(if (setting.writable) 1f else .5f).heightIn(min = 56.dp).padding(horizontal = 18.dp, vertical = 8.dp),
            Arrangement.spacedBy(14.dp), Alignment.CenterVertically,
        ) {
            Words(Names.of(setting.name), Modifier.weight(1f))
            Words(Names.value(setting.name, setting.value), Modifier.weight(.8f), color = look.soft, align = TextAlign.End)
        }
    }
}

@Composable
private fun Field(text: TextFieldState, hint: String, modifier: Modifier = Modifier) {
    val look = LocalLook.current
    val style = TextStyle(color = look.ink, fontSize = 16.sp, fontFamily = Cut.REGULAR.family)
    BasicTextField(
        text, modifier.fillMaxWidth().semantics { contentDescription = hint }, textStyle = style,
        lineLimits = TextFieldLineLimits.SingleLine, cursorBrush = SolidColor(look.red),
        decorator = { field ->
            Box(Modifier.height(50.dp).background(look.plate, CircleShape).border(1.dp, look.edge, CircleShape).padding(horizontal = 20.dp), Alignment.CenterStart) {
                if (text.text.isEmpty()) Words(hint, color = look.soft)
                field()
            }
        },
    )
}

/** The values of one setting, over the bottom of the screen. */
@Composable
private fun Sheet(setting: Setting, onClose: () -> Unit, onChoose: (String) -> Unit) {
    val look = LocalLook.current
    BackHandler(onBack = onClose)
    Box(Modifier.fillMaxSize().background(Color(0x99000000)).clickable(remember { MutableInteractionSource() }, null, onClick = onClose), Alignment.BottomCenter) {
        Column(
            Modifier.fillMaxWidth().padding(top = 60.dp).clip(RoundedCornerShape(topStart = 26.dp, topEnd = 26.dp)).background(look.body)
                .clickable(remember { MutableInteractionSource() }, null) {}.imePadding(),
        ) {
            Words(Names.of(setting.name), Modifier.padding(start = 24.dp, end = 24.dp, top = 22.dp, bottom = 12.dp).semantics { heading() }, 21.sp, cut = Cut.WIDE)
            if (setting.choices.isEmpty()) Typed(setting, onChoose) else Choices(setting, onChoose)
        }
    }
}

@Composable
private fun Choices(setting: Setting, onChoose: (String) -> Unit) {
    val look = LocalLook.current
    val start = setting.choices.indexOf(setting.value)
    LazyColumn(state = rememberLazyListState((start - 2).coerceAtLeast(0)), contentPadding = PaddingValues(bottom = 16.dp)) {
        items(setting.choices) { choice ->
            val here = choice == setting.value
            Row(Modifier.fillMaxWidth().clickable(role = Role.RadioButton) { onChoose(choice) }.heightIn(min = 54.dp).padding(horizontal = 24.dp), verticalAlignment = Alignment.CenterVertically) {
                Words(Names.value(setting.name, choice), Modifier.weight(1f), 17.sp, weight = if (here) 700 else 400)
                if (here) Spacer(Modifier.size(12.dp).background(look.red, CircleShape))
            }
        }
    }
}

@Composable
private fun Typed(setting: Setting, onChoose: (String) -> Unit) {
    val look = LocalLook.current
    val text = rememberTextFieldState(setting.value)
    Column(Modifier.padding(start = 20.dp, end = 20.dp, bottom = 22.dp), Arrangement.spacedBy(14.dp)) {
        setting.range?.let { Words(it, Modifier.padding(horizontal = 4.dp), color = look.soft) }
        Field(text, Names.of(setting.name))
        Box(Modifier.fillMaxWidth().height(52.dp).clip(CircleShape).background(look.ink).clickable(role = Role.Button) { onChoose(text.text.trim().toString()) }, Alignment.Center) {
            Words(stringResource(R.string.change), color = look.body, weight = 700)
        }
    }
}
