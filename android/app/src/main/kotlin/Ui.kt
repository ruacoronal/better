package io.github.ruacoronal.better

import android.os.Build
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.BlurEffect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.TileMode
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.layer.GraphicsLayer
import androidx.compose.ui.graphics.layer.drawLayer
import androidx.compose.ui.graphics.rememberGraphicsLayer
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInWindow
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.ExperimentalTextApi
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontVariation
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

// ---- Dil ----

var turkish by mutableStateOf(true)
fun tr(tr: String, en: String) = if (turkish) tr else en
/** Sayılı yazı; Türkçede çoğul eki yoktur. */
fun trn(n: Int, tr: String, one: String, many: String) = (if (turkish) tr else if (n == 1) one else many).format(n)
fun kindName(k: Kind) = when (k) {
    Kind.PHOTO -> tr("Fotoğraf", "Photos")
    Kind.VIDEO -> tr("Videolar", "Videos")
    Kind.SCREENSHOT -> tr("Ekran görüntüleri", "Screenshots")
    Kind.GIF -> tr("Hareketli resimler", "Animated")
    Kind.PANO -> tr("Panoramalar", "Panoramas")
    Kind.RAW -> "RAW"
    Kind.SELFIE -> tr("Selfieler", "Selfies")
    Kind.MOTION -> tr("Hareketli fotoğraflar", "Motion photos")
    Kind.SLOW -> tr("Ağır çekimler", "Slo-mo")
    Kind.RECORDING -> tr("Ekran kayıtları", "Screen recordings")
    Kind.TEXT -> tr("Belgeler ve yazılar", "Documents and text")
    Kind.RECEIPT -> tr("Fiş ve faturalar", "Receipts")
    Kind.CODE -> tr("QR kodları", "QR codes")
}

// ---- Yazı ve simgeler ----

@OptIn(ExperimentalTextApi::class)
private fun inter(w: Int) = Font(R.font.inter, FontWeight(w), variationSettings = FontVariation.Settings(FontVariation.weight(w)))
val Inter = FontFamily(inter(400), inter(500), inter(600), inter(700))
private val Line = FontFamily(Font(R.font.phosphor))
private val Fill = FontFamily(Font(R.font.phosphor_fill))

// Phosphor simge kodları
object Ic {
    const val image = 0xe2ca
    const val images = 0xe836
    const val squaresFour = 0xe464
    const val magnifyingGlass = 0xe30c
    const val slidersHorizontal = 0xe434
    const val gear = 0xe270
    const val caretLeft = 0xe138
    const val caretRight = 0xe13a
    const val caretDown = 0xe136
    const val x = 0xe4f6
    const val xCircle = 0xe4f8
    const val check = 0xe182
    const val checkCircle = 0xe184
    const val circle = 0xe18a
    const val heart = 0xe2a8
    const val shareNetwork = 0xe408
    const val trash = 0xe4a6
    const val pencilSimple = 0xe3b4
    const val info = 0xe2ce
    const val dotsThree = 0xe1fe
    const val dotsThreeVertical = 0xe208
    const val star = 0xe46a
    const val tag = 0xe478
    const val folder = 0xe24a
    const val folderSimplePlus = 0xe25e
    const val folderOpen = 0xe256
    const val eye = 0xe220
    const val eyeSlash = 0xe224
    const val lock = 0xe2fa
    const val lockOpen = 0xe306
    const val play = 0xe3d0
    const val pause = 0xe39e
    const val speakerHigh = 0xe44a
    const val speakerSlash = 0xe45a
    const val repeat = 0xe3f6
    const val fastForward = 0xe6a6
    const val rewind = 0xe6a8
    const val pictureInPicture = 0xe64c
    const val closedCaptioning = 0xe1a4
    const val camera = 0xe10e
    const val scissors = 0xeae0
    const val crop = 0xe1d4
    const val arrowClockwise = 0xe036
    const val arrowCounterClockwise = 0xe038
    const val arrowUUpLeft = 0xe08a
    const val arrowUUpRight = 0xe08c
    const val flipHorizontal = 0xed6a
    const val sun = 0xe472
    const val circleHalf = 0xe18c
    const val drop = 0xe210
    const val thermometerSimple = 0xe5cc
    const val palette = 0xe6c8
    const val sparkle = 0xe6a2
    const val triangle = 0xe4b0
    const val aperture = 0xe00a
    const val paintBrush = 0xe6f0
    const val pen = 0xe3aa
    const val arrowUpRight = 0xe092
    const val rectangle = 0xe3f0
    const val textT = 0xe48a
    const val highlighterCircle = 0xe632
    const val checkerboard = 0xe8c4
    const val square = 0xe45e
    const val plus = 0xe3d4
    const val minus = 0xe32a
    const val mapPin = 0xe316
    const val calendarBlank = 0xe10a
    const val clock = 0xe19a
    const val hardDrives = 0xe2a0
    const val copy = 0xe1ca
    const val copySimple = 0xe1cc
    const val slideshow = 0xed32
    const val layout = 0xe6d6
    const val gridFour = 0xe296
    const val filmStrip = 0xe792
    const val gif = 0xe274
    const val monitor = 0xe32e
    const val deviceMobile = 0xe1e0
    const val panorama = 0xeaa2
    const val fileImage = 0xea24
    const val qrCode = 0xe3e6
    const val arrowsOut = 0xe0a2
    const val arrowsInSimple = 0xe09e
    const val shieldCheck = 0xe40c
    const val moon = 0xe330
    const val translate = 0xe4a2
    const val fingerprint = 0xe23e
    const val scales = 0xe750
    const val downloadSimple = 0xe20c
    const val floppyDisk = 0xe248
    const val musicNotes = 0xe340
    const val gauge = 0xe628
    const val subtitles = 0xe1a8
    const val videoCamera = 0xe4da
    const val stop = 0xe46c
    const val selectionAll = 0xe746
    const val recycle = 0xe75a
    const val clockCounterClockwise = 0xe1a0
    const val textbox = 0xeb0a
    const val funnel = 0xe266
    const val stack = 0xe466
    const val globeSimpleX = 0xe284
    const val wifiSlash = 0xe4f2
    const val hash = 0xe2a2
    const val imageSquare = 0xe2cc
    const val swatches = 0xe5b8
    const val ruler = 0xe6b8
    const val rows = 0xe5a2
    const val link = 0xe2e2
    const val cameraRotate = 0xe7a4
    const val export = 0xeaf0
    const val house = 0xe2c2
    const val books = 0xe758
    const val user = 0xe4c2
    const val cloudSlash = 0xe1b6
    const val warningCircle = 0xe4e2
    const val sortAscending = 0xe444
    const val arrowsHorizontal = 0xeb06
    const val frameCorners = 0xe626
    const val arrowsDownUp = 0xe098
    const val magicWand = 0xe6b6
    const val sticker = 0xe5ac
    const val scan = 0xebb6
    const val mapTrifold = 0xe31a
    const val printer = 0xe3dc
    const val receipt = 0xe3ec
    const val calendarDots = 0xe7b4
    const val funnelSimple = 0xe268
    const val notePencil = 0xe34c
    const val clipboardText = 0xe198
    const val userFocus = 0xe6fc
    const val timer = 0xe492
    const val record = 0xe3ee
    const val eyes = 0xee5c
    const val phone = 0xe3b8
    const val envelope = 0xe218
    const val whatsapp = 0xe5d0
    const val live = 0xe604
    const val confetti = 0xe81a
}

@Composable
fun Icon(code: Int, size: Dp = 24.dp, color: Color = Skin.now.text, fill: Boolean = false, modifier: Modifier = Modifier) {
    val sp = with(androidx.compose.ui.platform.LocalDensity.current) { size.toSp() }
    Text(String(Character.toChars(code)), modifier.clearAndSetSemantics {}, color = color, fontSize = sp, lineHeight = sp, fontFamily = if (fill) Fill else Line, maxLines = 1)
}

// ---- Renkler ----

@Immutable
class Skin(val dark: Boolean, val bg: Color, val card: Color, val text: Color, val dim: Color, val fill: Color, val line: Color, val glass: Color, val solid: Color, val accent: Color, val danger: Color) {
    companion object {
        val local = staticCompositionLocalOf { LIGHT }
        val now: Skin @Composable get() = local.current
    }
}
val LIGHT = Skin(false, Color(0xFFF4F4F7), Color.White, Color(0xF2000000), Color(0x99000000), Color(0x0F000000), Color(0x1A000000), Color(0xB8FAFAFC), Color(0xF7F8F8FA), Color(0xFF0066D6), Color(0xFFD70015))
val DARK = Skin(true, Color.Black, Color(0xFF1C1C1E), Color(0xF5FFFFFF), Color(0xA6FFFFFF), Color(0x1FFFFFFF), Color(0x26FFFFFF), Color(0xA01C1C20), Color(0xF21A1A1C), Color(0xFF4DA3FF), Color(0xFFFF6961))

@Composable
fun BetterTheme(dark: Boolean, content: @Composable () -> Unit) {
    val s = if (dark) DARK else LIGHT
    val c = (if (dark) darkColorScheme() else lightColorScheme()).copy(primary = s.accent, background = s.bg, surface = s.card, onSurface = s.text, onBackground = s.text, surfaceContainerLow = s.card, error = s.danger)
    MaterialTheme(colorScheme = c) {
        CompositionLocalProvider(Skin.local provides s, androidx.compose.material3.LocalTextStyle provides TextStyle(fontFamily = Inter, color = s.text, letterSpacing = (-0.01).sp), content = content)
    }
}

@Composable
fun T(s: String, size: TextUnit = 16.sp, w: Int = 400, color: Color = Skin.now.text, modifier: Modifier = Modifier, max: Int = Int.MAX_VALUE, align: TextAlign? = null) =
    Text(s, modifier, color = color, fontSize = size, lineHeight = size * 1.3f, fontWeight = FontWeight(w), maxLines = max, overflow = TextOverflow.Ellipsis, textAlign = align)

// ---- Buzlu cam ----

/** Arkadaki içeriğin çizimi ve ekrandaki yeri. Camın altında kalan bölüm bu katmandan bulanıklaştırılır. */
class Backdrop(val layer: GraphicsLayer) { var at by mutableStateOf(Offset.Zero) }
val LocalBackdrop = staticCompositionLocalOf<Backdrop?> { null }

@Composable
fun rememberBackdrop(): Backdrop { val l = rememberGraphicsLayer(); return remember(l) { Backdrop(l) } }

fun Modifier.backdrop(b: Backdrop) = this.onGloballyPositioned { b.at = it.positionInWindow() }.drawWithContent {
    b.layer.record { this@drawWithContent.drawContent() }
    drawLayer(b.layer)
}

fun Modifier.glass(shape: Shape): Modifier = composed {
    val s = Skin.now
    val b = LocalBackdrop.current
    val blurred = b != null && Build.VERSION.SDK_INT >= 31
    var at by remember { mutableStateOf(Offset.Zero) }
    val layer = rememberGraphicsLayer()
    this.onGloballyPositioned { at = it.positionInWindow() }
        .clip(shape)
        .drawWithContent {
            if (blurred) {
                val r = 22.dp.toPx()
                layer.renderEffect = BlurEffect(r, r, TileMode.Clamp)
                layer.record { drawRect(s.bg); translate(b!!.at.x - at.x, b.at.y - at.y) { drawLayer(b.layer) } }
                drawLayer(layer)
                drawRect(s.glass)
            } else drawRect(s.solid)
            drawContent()
        }
        .border(0.7.dp, if (s.dark) Color(0x2EFFFFFF) else Color(0x99FFFFFF), shape)
}

// ---- Düğmeler ----

/** Dokunulunca hafifçe küçülen yüzey. */
fun Modifier.press(label: String? = null, on: Boolean = true, chosen: Boolean? = null, state: String? = null, click: () -> Unit): Modifier = composed {
    val i = remember { MutableInteractionSource() }
    val down by i.collectIsPressedAsState()
    val k by animateFloatAsState(if (down) 0.94f else 1f, label = "bas")
    this.graphicsLayer { scaleX = k; scaleY = k; alpha = if (on) 1f else 0.35f }
        .clickable(i, null, enabled = on, role = Role.Button, onClick = click)
        .semantics { label?.let { contentDescription = it }; chosen?.let { selected = it }; state?.let { stateDescription = it } }
}

@Composable
fun IconBtn(code: Int, label: String, modifier: Modifier = Modifier, color: Color = Skin.now.text, fill: Boolean = false, on: Boolean = true, chosen: Boolean? = null, size: Dp = 24.dp, click: () -> Unit) =
    Box(modifier.size(48.dp).press(label, on, chosen, click = click), Alignment.Center) { Icon(code, size, color, fill) }

/** Simge ve altında adı: araç çubukları için. */
@Composable
fun Tool(code: Int, label: String, color: Color = Skin.now.text, fill: Boolean = false, on: Boolean = true, chosen: Boolean? = null, modifier: Modifier = Modifier, click: () -> Unit) =
    Column(modifier.widthIn(min = 60.dp).heightIn(min = 52.dp).press(null, on, chosen, click = click).padding(horizontal = 6.dp, vertical = 5.dp), Arrangement.Center, Alignment.CenterHorizontally) {
        Icon(code, 24.dp, color, fill)
        T(label, 11.sp, 500, color, Modifier.padding(top = 2.dp), max = 1)
    }

@Composable
fun Pill(text: String, modifier: Modifier = Modifier, icon: Int = 0, main: Boolean = false, danger: Boolean = false, on: Boolean = true, chosen: Boolean? = null, click: () -> Unit) {
    val s = Skin.now
    val solid = main || chosen == true
    val c = if (solid) (if (s.dark) Color.Black else Color.White) else if (danger) s.danger else s.text
    Row(
        modifier.heightIn(min = 48.dp).press(null, on, chosen, click = click).padding(vertical = 4.dp).clip(CircleShape).background(if (solid) s.accent else s.fill).padding(horizontal = 16.dp, vertical = 9.dp),
        Arrangement.Center, Alignment.CenterVertically,
    ) {
        if (icon != 0) { Icon(icon, 18.dp, c); Spacer(Modifier.size(7.dp)) }
        T(text, 15.sp, 600, c, max = 1)
    }
}

@Composable
fun Card(modifier: Modifier = Modifier, content: @Composable ColumnScope.() -> Unit) =
    Column(modifier.fillMaxWidth().clip(RoundedCornerShape(20.dp)).background(Skin.now.card).padding(vertical = 4.dp), content = content)

/** Liste satırı: simge, başlık, açıklama ve sağda isteğe bağlı içerik. */
@Composable
fun Line(title: String, sub: String? = null, icon: Int = 0, color: Color = Skin.now.text, state: String? = null, end: @Composable RowScope.() -> Unit = {}, click: (() -> Unit)? = null) =
    Row(Modifier.fillMaxWidth().then(if (click != null) Modifier.press(state = state, click = click) else Modifier).heightIn(min = 54.dp).padding(horizontal = 16.dp, vertical = 9.dp), Arrangement.spacedBy(14.dp), Alignment.CenterVertically) {
        if (icon != 0) Icon(icon, 23.dp, if (color == Skin.now.text) Skin.now.accent else color)
        Column(Modifier.weight(1f)) { T(title, 16.sp, 500, color); if (sub != null) T(sub, 13.sp, color = Skin.now.dim) }
        end()
    }

@Composable
fun Toggle(title: String, sub: String? = null, icon: Int = 0, on: Boolean, change: (Boolean) -> Unit) =
    Line(title, sub, icon, state = if (on) tr("açık", "on") else tr("kapalı", "off"), end = {
        Switch(on, null, colors = SwitchDefaults.colors(checkedTrackColor = Skin.now.accent, checkedThumbColor = Color.White, uncheckedBorderColor = Color.Transparent, uncheckedTrackColor = Skin.now.line, uncheckedThumbColor = Color.White))
    }) { change(!on) }

@Composable
fun Head(text: String, modifier: Modifier = Modifier) = T(text, 21.sp, 700, modifier = modifier.padding(start = 4.dp, top = 22.dp, bottom = 10.dp).semantics { heading() })

/** İnce çizgi ve yuvarlak tutamak. Sıfırı ortada olan ayarlarda dolgu ortadan başlar. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun Bar(value: Float, range: ClosedFloatingPointRange<Float>, label: String, state: String, modifier: Modifier = Modifier, done: () -> Unit = {}, change: (Float) -> Unit) {
    val on = Skin.now.accent
    val off = if (Skin.now.dark) Color(0x4DFFFFFF) else Skin.now.line
    val span = range.endInclusive - range.start
    val from = if (range.start < 0) -range.start / span else 0f
    val st = remember(range) { androidx.compose.material3.SliderState(value, trackRange = range) }
    if (st.value != value) st.value = value
    Slider(
        state = st, onValueChange = change, modifier = modifier.semantics { contentDescription = label; stateDescription = state }, onValueChangeFinished = done,
        thumb = { Box(Modifier.size(24.dp).shadow(3.dp, CircleShape).background(Color.White, CircleShape)) },
        track = {
            androidx.compose.foundation.Canvas(Modifier.fillMaxWidth().height(5.dp)) {
                val at = (value - range.start) / span * size.width
                val zero = from * size.width
                val r = androidx.compose.ui.geometry.CornerRadius(size.height / 2)
                drawRoundRect(off, cornerRadius = r)
                drawRoundRect(on, androidx.compose.ui.geometry.Offset(minOf(at, zero), 0f), androidx.compose.ui.geometry.Size(kotlin.math.abs(at - zero), size.height), r)
            }
        },
    )
}

// ---- Alt sayfa ve sorular ----

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun Sheet(close: () -> Unit, content: @Composable ColumnScope.() -> Unit) =
    ModalBottomSheet(close, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true), containerColor = if (Skin.now.dark) Color(0xFF161618) else Skin.now.bg, contentWindowInsets = { WindowInsets(0) }) {
        Column(Modifier.fillMaxWidth().padding(horizontal = 16.dp).navigationBarsPadding().padding(bottom = 16.dp), content = content)
    }

/** Tek satırlık yazı soran alt sayfa. */
@Composable
fun AskText(title: String, start: String, ok: String, hints: List<String> = emptyList(), close: () -> Unit, done: (String) -> Unit) = Sheet(close) {
    var v by remember { mutableStateOf(start) }
    T(title, 20.sp, 700)
    Spacer(Modifier.height(12.dp))
    Field(v, title, Modifier.fillMaxWidth(), focus = true, go = { if (v.isNotBlank()) { done(v); close() } }) { v = it }
    if (hints.isNotEmpty()) androidx.compose.foundation.layout.FlowRow(Modifier.padding(top = 10.dp), Arrangement.spacedBy(8.dp)) { for (h in hints.take(12)) Pill(h) { done(h); close() } }
    Spacer(Modifier.height(14.dp))
    Pill(ok, Modifier.fillMaxWidth(), main = true, on = v.isNotBlank()) { done(v); close() }
}

@Composable
fun Confirm(title: String, text: String, ok: String, danger: Boolean = false, close: () -> Unit, done: () -> Unit) = Sheet(close) {
    T(title, 20.sp, 700)
    T(text, 15.sp, color = Skin.now.dim, modifier = Modifier.padding(top = 8.dp, bottom = 16.dp))
    Pill(ok, Modifier.fillMaxWidth(), main = !danger, danger = danger) { done(); close() }
    Pill(tr("Vazgeç", "Cancel"), Modifier.fillMaxWidth(), click = close)
}

@Composable
fun Field(v: String, hint: String, modifier: Modifier = Modifier, icon: Int = 0, focus: Boolean = false, go: () -> Unit = {}, change: (String) -> Unit) {
    val s = Skin.now
    val f = remember { FocusRequester() }
    BasicTextField(
        v, change, modifier.heightIn(min = 48.dp).focusRequester(f).semantics { contentDescription = hint }, singleLine = true, textStyle = TextStyle(fontFamily = Inter, fontSize = 17.sp, color = s.text), cursorBrush = SolidColor(s.accent),
        keyboardOptions = KeyboardOptions(KeyboardCapitalization.Sentences, imeAction = if (icon == 0) ImeAction.Done else ImeAction.Search), keyboardActions = KeyboardActions { go(); defaultKeyboardAction(ImeAction.Done) },
        decorationBox = { inner ->
            Row(Modifier.clip(RoundedCornerShape(14.dp)).background(s.fill).padding(horizontal = 14.dp, vertical = 12.dp), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
                if (icon != 0) Icon(icon, 20.dp, s.dim)
                Box(Modifier.weight(1f)) { if (v.isEmpty()) T(hint, 17.sp, color = s.dim, max = 1); inner() }
                if (v.isNotEmpty() && icon != 0) Box(Modifier.size(24.dp).press(tr("Temizle", "Clear")) { change("") }, Alignment.Center) { Icon(Ic.xCircle, 20.dp, s.dim, true) }
            }
        },
    )
    if (focus) LaunchedEffect(Unit) { f.requestFocus() }
}

/** Boş bölümler için simge, başlık ve ne yapılabileceği. */
@Composable
fun Empty(icon: Int, title: String, text: String, modifier: Modifier = Modifier, action: @Composable () -> Unit = {}) =
    Column(modifier.fillMaxSize().padding(40.dp), Arrangement.Center, Alignment.CenterHorizontally) {
        Icon(icon, 64.dp, Skin.now.dim)
        T(title, 20.sp, 700, modifier = Modifier.padding(top = 14.dp), align = TextAlign.Center)
        T(text, 15.sp, color = Skin.now.dim, modifier = Modifier.padding(top = 6.dp, bottom = 18.dp).widthIn(max = 360.dp), align = TextAlign.Center)
        action()
    }

/** Alt ekranların ortak iskeleti: camdan üst çubuk ve altında kayan içerik. */
@Composable
fun Screen(title: String, back: () -> Unit, actions: @Composable RowScope.() -> Unit = {}, content: @Composable BoxScope.(PaddingValues) -> Unit) {
    val b = rememberBackdrop()
    Box(Modifier.fillMaxSize().background(Skin.now.bg)) {
        Box(Modifier.fillMaxSize().backdrop(b).background(Skin.now.bg)) { content(barPadding(64.dp, 24.dp)) }
        CompositionLocalProvider(LocalBackdrop provides b) {
            Row(Modifier.topEdge().padding(horizontal = 12.dp, vertical = 6.dp).fillMaxWidth().glass(CircleShape).padding(horizontal = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                IconBtn(Ic.caretLeft, tr("Geri", "Back"), click = back)
                T(title, 18.sp, 700, modifier = Modifier.weight(1f).padding(horizontal = 4.dp).semantics { heading() }, max = 1)
                actions()
            }
        }
    }
}

/** Üst çubuklar: durum çubuğunun, çentiğin ve yan ekranda yana geçen tuş şeridinin dışında kalır. */
@Composable
fun Modifier.topEdge() = windowInsetsPadding(WindowInsets.safeDrawing.only(androidx.compose.foundation.layout.WindowInsetsSides.Top + androidx.compose.foundation.layout.WindowInsetsSides.Horizontal))

@Composable
fun barPadding(top: Dp, bottom: Dp): PaddingValues {
    val v = WindowInsets.safeDrawing.asPaddingValues()
    val d = androidx.compose.ui.platform.LocalLayoutDirection.current
    return PaddingValues(v.calculateLeftPadding(d), v.calculateTopPadding() + top, v.calculateRightPadding(d), v.calculateBottomPadding() + bottom)
}
