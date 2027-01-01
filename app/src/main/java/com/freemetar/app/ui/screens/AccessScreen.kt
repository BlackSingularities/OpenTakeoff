package com.freemetar.app.ui.screens

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.freemetar.app.BuildConfig
import com.freemetar.app.MainViewModel
import com.freemetar.app.R
import com.freemetar.app.UpdateState
import com.freemetar.app.data.AccessStep
import com.freemetar.app.domain.flightCount
import com.freemetar.app.domain.loc
import com.freemetar.app.ui.theme.COFFEE_URL
import com.freemetar.app.ui.theme.Fm
import com.freemetar.app.ui.theme.PAYPAL_URL

private const val PAGE_URL = "https://redzikowski.com/portfolio/opentakeoff"

@Composable
private fun Block(content: @Composable ColumnScope.() -> Unit) = Column(
    Modifier.fillMaxWidth().background(Fm.c.terrain, RoundedCornerShape(14.dp)).padding(16.dp),
    verticalArrangement = Arrangement.spacedBy(10.dp), content = content,
)

@Composable
private fun Heading(text: String) = Text(text, style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold, color = Fm.c.ink)

@Composable
private fun Para(text: String) = Text(text, style = MaterialTheme.typography.bodyMedium, color = Fm.c.ink2)

/**
 * Ekran aktywacji (donationware): adres i kod z maila, skąd wziąć dostęp oraz eksport dziennika,
 * który działa bez kodu, żeby nikt nie stracił swoich lotów.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun AccessScreen(vm: MainViewModel) {
    val state by vm.access.state.collectAsStateWithLifecycle()
    val logs by vm.flightLogs.collectAsStateWithLifecycle()
    val message by vm.flightMessage.collectAsStateWithLifecycle()
    val update by vm.update.collectAsStateWithLifecycle()
    val uri = LocalUriHandler.current
    val ctx = LocalContext.current
    var email by rememberSaveable { mutableStateOf(vm.access.lastEmail) }
    var code by rememberSaveable { mutableStateOf("") }
    val saveOab = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/gzip")) { u -> u?.let { vm.exportFlightArchive(ctx, it) } }
    val saveGpx = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/gpx+xml")) { u -> u?.let { vm.exportAllGpx(ctx, it) } }
    val gap = Arrangement.spacedBy(8.dp)

    Box(Modifier.fillMaxSize().background(Fm.c.paper).statusBarsPadding().navigationBarsPadding().imePadding(), contentAlignment = Alignment.TopCenter) {
        Column(
            Modifier.widthIn(max = 640.dp).fillMaxSize().verticalScroll(rememberScrollState()).padding(20.dp),
            verticalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            Column(Modifier.fillMaxWidth().padding(vertical = 8.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = gap) {
                Image(painterResource(R.drawable.opentakeoff_mark), null, Modifier.size(64.dp))
                Text(loc("access.title"), style = MaterialTheme.typography.headlineSmall, fontWeight = FontWeight.Bold, color = Fm.c.ink)
            }

            Block {
                when (state.step) {
                    AccessStep.OPEN, AccessStep.CHECKING -> Para(loc("access.checking"))
                    AccessStep.EMAIL -> {
                        Para(loc("access.email_hint"))
                        OutlinedTextField(
                            email, { email = it }, Modifier.fillMaxWidth(), label = { Text(loc("access.email")) }, singleLine = true,
                            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Email, imeAction = ImeAction.Send),
                            keyboardActions = KeyboardActions(onSend = { vm.access.sendCode(email) }),
                        )
                    }
                    AccessStep.CODE -> {
                        Para(loc("access.code_hint", email.trim()))
                        OutlinedTextField(
                            code, { v -> code = v.filter { it in '0'..'9' }.take(6) }, Modifier.fillMaxWidth(), label = { Text(loc("access.code")) }, singleLine = true,
                            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.NumberPassword, imeAction = ImeAction.Done),
                            keyboardActions = KeyboardActions(onDone = { vm.access.verify(email, code) }),
                        )
                    }
                }
                state.error?.let { Text(it, color = Fm.c.ifr, fontSize = 14.sp) }
                if (state.step == AccessStep.EMAIL) FlowRow(horizontalArrangement = gap) {
                    Button({ vm.access.sendCode(email) }, enabled = !state.busy) { Text(loc(if (state.busy) "access.sending" else "access.send_code")) }
                    OutlinedButton({ vm.access.haveCode(email) }, enabled = !state.busy) { Text(loc("access.have_code")) }
                }
                if (state.step == AccessStep.CODE) FlowRow(horizontalArrangement = gap) {
                    Button({ vm.access.verify(email, code) }, enabled = !state.busy) { Text(loc("access.activate")) }
                    OutlinedButton({ vm.access.sendCode(email) }, enabled = !state.busy) { Text(loc("access.new_code")) }
                    TextButton({ vm.access.changeEmail() }, enabled = !state.busy) { Text(loc("access.change_email")) }
                }
            }

            Block {
                Heading(loc("access.data_title"))
                Para(if (logs.isEmpty()) loc("access.data_empty") else loc("access.data_text", flightCount(logs.size)))
                if (logs.isNotEmpty()) FlowRow(horizontalArrangement = gap) {
                    OutlinedButton({ saveOab.launch("OpenTakeoff-loty.oab") }) { Text(loc("access.export_oab")) }
                    OutlinedButton({ saveGpx.launch("OpenTakeoff-loty.gpx") }) { Text(loc("access.export_gpx")) }
                }
                message?.let { Text(it, color = Fm.c.ink, fontSize = 14.sp) }
            }

            Block {
                Heading(loc("access.what_title"))
                Para(loc("access.what_text"))
                FlowRow(horizontalArrangement = gap) {
                    Button({ uri.openUri(COFFEE_URL) }) { Text(loc("about_section.buy_me_a_coffee")) }
                    Button({ uri.openUri(PAYPAL_URL) }) { Text("PayPal") }
                    TextButton({ uri.openUri(PAGE_URL) }) { Text(loc("access.more")) }
                }
                Heading(loc("access.shared_title"))
                Para(loc("access.shared_text"))
                Heading(loc("access.why_title"))
                Para(loc("access.why_text"))
            }

            FlowRow(horizontalArrangement = gap) {
                TextButton({ vm.checkForUpdate() }, enabled = update !is UpdateState.Checking && update !is UpdateState.Downloading) {
                    Text(if (update is UpdateState.UpToDate) loc("about_section.you_have_the_latest_version") else loc("about_section.check") + " · " + BuildConfig.VERSION_NAME)
                }
                com.freemetar.app.feedback.FeedbackEntry { open -> TextButton({ open() }) { Text(loc("common.report_a_bug_or_suggestion")) } }
            }
        }
    }
}
