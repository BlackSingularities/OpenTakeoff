package com.freemetar.app.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.ArrowBack
import androidx.compose.material.icons.filled.CheckCircle
import androidx.compose.material.icons.outlined.CheckCircle
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.freemetar.app.data.link.LinkChecklists
import com.freemetar.app.domain.loc
import com.freemetar.app.ui.theme.Fm
import com.freemetar.app.ui.theme.Mono

/** Checklista z komputera: odhaczenie tutaj odhacza też na komputerze i odwrotnie. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun LinkChecklistsScreen(
    set: LinkChecklists,
    onBack: () -> Unit,
    onToggle: (list: Int, item: Int, done: Boolean) -> Unit,
    onSelect: (Int) -> Unit,
    onReset: () -> Unit,
) {
    val c = Fm.c
    val current = set.current.coerceIn(0, set.lists.lastIndex)
    val list = set.lists[current]
    val done = list.items.count { it.done }
    val green = Color(0xFF3CCF7A)
    val scroll = rememberLazyListState()
    val next = list.items.indexOfFirst { !it.done }
    // Następna pozycja zawsze na ekranie (jedna odhaczona nad nią dla kontekstu)
    LaunchedEffect(set.id, current, next) { if (next >= 0) scroll.animateScrollToItem((next - 1).coerceAtLeast(0)) }
    Scaffold(topBar = {
        TopAppBar(
            title = {
                Column {
                    Text(set.name, fontSize = 18.sp, maxLines = 1)
                    Text(loc("checklists.from_computer"), fontSize = 11.sp, color = c.ink2, maxLines = 1)
                }
            },
            navigationIcon = { IconButton(onClick = onBack) { Icon(Icons.AutoMirrored.Outlined.ArrowBack, null) } },
            actions = { TextButton(onClick = onReset) { Text(loc("checklists.start_over")) } },
        )
    }) { pad ->
        Column(Modifier.fillMaxSize().padding(pad)) {
            Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(horizontal = 12.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                set.lists.forEachIndexed { i, l ->
                    val full = l.items.isNotEmpty() && l.items.all { it.done }
                    FilterChip(
                        selected = i == current, onClick = { onSelect(i) }, label = { Text(l.name) },
                        leadingIcon = if (full) ({ Icon(Icons.Filled.CheckCircle, null, tint = green, modifier = Modifier.size(16.dp)) }) else null,
                    )
                }
            }
            Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp), horizontalArrangement = Arrangement.SpaceBetween) {
                Text("$done / ${list.items.size}", fontFamily = Mono, fontSize = 14.sp, color = c.ink)
                if (done == list.items.size) Text(loc("checklists.completed"), fontSize = 14.sp, color = green, fontWeight = FontWeight.Bold)
            }
            LinearProgressIndicator(progress = { if (list.items.isEmpty()) 0f else done.toFloat() / list.items.size }, modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp))
            LazyColumn(Modifier.weight(1f).fillMaxWidth().padding(16.dp), state = scroll, verticalArrangement = Arrangement.spacedBy(8.dp)) {
                itemsIndexed(list.items) { i, it ->
                    Row(
                        Modifier.fillMaxWidth().clip(RoundedCornerShape(8.dp))
                            .background(if (it.done) green.copy(alpha = 0.14f) else c.card)
                            .border(1.dp, if (it.done) green else if (i == next) c.ink2 else c.rule, RoundedCornerShape(8.dp))
                            .clickable { onToggle(current, i, !it.done) }
                            .padding(12.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Column(Modifier.weight(1f)) {
                            Text(it.item, fontWeight = FontWeight.Medium, color = if (it.done) green else c.ink)
                            Text(it.resp, fontSize = 12.sp, fontFamily = Mono, color = c.ink2)
                            if (it.note.isNotBlank()) Text(it.note, fontSize = 11.sp, color = c.ink2)
                        }
                        if (it.auto) Text("SIM", fontSize = 10.sp, fontFamily = Mono, color = c.ink2, modifier = Modifier.padding(end = 8.dp))
                        Icon(if (it.done) Icons.Filled.CheckCircle else Icons.Outlined.CheckCircle, null, tint = if (it.done) green else c.ink2, modifier = Modifier.size(28.dp))
                    }
                }
            }
        }
    }
}
