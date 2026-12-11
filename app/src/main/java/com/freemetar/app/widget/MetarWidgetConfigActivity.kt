package com.freemetar.app.widget

import android.app.Activity
import android.appwidget.AppWidgetManager
import android.content.Intent
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Button
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.unit.dp
import com.freemetar.app.data.Prefs
import com.freemetar.app.data.Settings
import com.freemetar.app.domain.Lang
import com.freemetar.app.domain.loc
import com.freemetar.app.ui.theme.Fm
import com.freemetar.app.ui.theme.OpenTakeoffTheme

/** Wybór lotniska dla widżetu (przy dodawaniu i po przytrzymaniu widżetu). */
class MetarWidgetConfigActivity : ComponentActivity() {
    @OptIn(ExperimentalLayoutApi::class)
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val id = intent.getIntExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, AppWidgetManager.INVALID_APPWIDGET_ID)
        val result = Intent().putExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, id)
        // Wstecz = rezygnacja z dodania widżetu
        setResult(Activity.RESULT_CANCELED, result)
        if (id == AppWidgetManager.INVALID_APPWIDGET_ID) { finish(); return }
        val settingsFlow = Prefs(this).settings
        fun done(icao: String) {
            MetarWidget.setAirport(this, id, icao)
            setResult(Activity.RESULT_OK, result)
            finish()
        }
        val system = android.content.res.Resources.getSystem().configuration.locales[0]
        setContent {
            val settings by settingsFlow.collectAsState(Settings())
            Lang.activate(Lang.resolve(settings.language, system))
            var text by remember { mutableStateOf(MetarWidget.airport(this, id).orEmpty()) }
            val valid = text.length == 4 && text.all { it.isLetterOrDigit() }
            OpenTakeoffTheme(settings.themeMode) {
                Column(
                    Modifier.fillMaxSize().background(Fm.c.paper).systemBarsPadding().padding(20.dp),
                    verticalArrangement = Arrangement.spacedBy(14.dp),
                ) {
                    Text(loc("widget.pick_airport"), style = MaterialTheme.typography.titleLarge, color = Fm.c.ink)
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        (settings.favorites + settings.recent).distinct().forEach { a ->
                            FilterChip(selected = a == text, onClick = { done(a) }, label = { Text(a) })
                        }
                    }
                    OutlinedTextField(
                        value = text, onValueChange = { text = it.trim().uppercase().take(4) },
                        label = { Text("ICAO") }, singleLine = true, modifier = Modifier.fillMaxWidth(),
                        keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Characters),
                    )
                    Button(onClick = { done(text) }, enabled = valid, modifier = Modifier.fillMaxWidth()) { Text(loc("widget.add")) }
                }
            }
        }
    }
}
