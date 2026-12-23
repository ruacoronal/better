package io.github.ruacoronal.better

import android.Manifest
import android.app.Activity
import android.app.Application
import android.app.PictureInPictureParams
import android.content.Context
import android.content.Intent
import android.content.SharedPreferences
import android.content.res.Configuration
import android.hardware.biometrics.BiometricManager
import android.hardware.biometrics.BiometricPrompt
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.CancellationSignal
import android.os.SystemClock
import android.util.Rational
import android.util.Size
import android.view.WindowManager
import androidx.activity.ComponentActivity
import androidx.activity.compose.LocalActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.IntentSenderRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.viewModels
import androidx.compose.animation.*
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.spring
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.*
import androidx.compose.runtime.*
import androidx.compose.ui.*
import androidx.compose.ui.draw.*
import androidx.compose.ui.graphics.*
import androidx.compose.ui.platform.*
import androidx.compose.ui.semantics.*
import androidx.compose.ui.unit.*
import coil3.ImageLoader
import coil3.PlatformContext
import coil3.SingletonImageLoader
import coil3.asImage
import coil3.decode.DataSource
import coil3.fetch.Fetcher
import coil3.fetch.ImageFetchResult
import coil3.gif.AnimatedImageDecoder
import coil3.key.Keyer
import coil3.memory.MemoryCache
import coil3.request.allowHardware
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

var themeChoice by mutableIntStateOf(0)
val inPip = mutableStateOf(false)
val nowPlaying = mutableStateOf(false)
private var secureTick by mutableIntStateOf(0)
fun secureChanged() { secureTick++ }

class App : Application(), SingletonImageLoader.Factory {
    val db by lazy { base(this) }
    val seen by lazy { insight(this) }
    val prefs: SharedPreferences by lazy { getSharedPreferences("ayar", MODE_PRIVATE) }

    override fun onCreate() {
        super.onCreate()
        themeChoice = prefs.getInt("tema", 0)
        speak(resources.configuration)
    }

    override fun newImageLoader(context: PlatformContext) = ImageLoader.Builder(context)
        .components {
            add(Keyer<Thumb> { t, _ -> "${t.uri}:${t.px}:${t.stamp}" })
            add(Fetcher.Factory<Thumb> { t, _, _ ->
                Fetcher { ImageFetchResult(contentResolver.loadThumbnail(t.uri, Size(t.px, t.px), null).asImage(), true, DataSource.DISK) }
            })
            add(AnimatedImageDecoder.Factory())
        }
        // Küçük resimleri Android zaten saklar; ikinci bir disk önbelleği yer kaplamaz.
        .diskCache(null)
        .memoryCache { MemoryCache.Builder().maxSizePercent(context, 0.3).build() }
        .fetcherCoroutineContext(Dispatchers.IO.limitedParallelism(8))
        .allowHardware(true)
        .build()
}

fun speak(c: Configuration) { turkish = c.locales[0].language == "tr" }

private fun Activity.secure() {
    val p = (application as App).prefs
    if (p.getBoolean("bilgisiz", false)) window.addFlags(WindowManager.LayoutParams.FLAG_SECURE) else window.clearFlags(WindowManager.LayoutParams.FLAG_SECURE)
}

/** Telefonun kendi kilidiyle doğrular. Ekran kilidi hiç yoksa soracak bir şey de yoktur. */
fun authenticate(c: Context, title: String, done: () -> Unit) {
    val k = BiometricManager.Authenticators.BIOMETRIC_WEAK or BiometricManager.Authenticators.DEVICE_CREDENTIAL
    if (!c.getSystemService(android.app.KeyguardManager::class.java).isDeviceSecure) return done()
    BiometricPrompt.Builder(c).setTitle("Better").setSubtitle(title).setAllowedAuthenticators(k).build()
        .authenticate(CancellationSignal(), c.mainExecutor, object : BiometricPrompt.AuthenticationCallback() { override fun onAuthenticationSucceeded(r: BiometricPrompt.AuthenticationResult) = done() })
}

/** Alt sayfaların bağlamı pencerenin kendisi değil, onu saran bir temadır. */
tailrec fun Context.activity(): Activity? = this as? Activity ?: (this as? android.content.ContextWrapper)?.baseContext?.activity()

fun enterPip(c: Context, w: Int, h: Int) {
    val a = c.activity() ?: return
    val r = if (w > 0 && h > 0) (w.toFloat() / h).coerceIn(0.42f, 2.38f) else 1.78f
    runCatching { a.enterPictureInPictureMode(PictureInPictureParams.Builder().setAspectRatio(Rational((r * 1000).toInt(), 1000)).build()) }
}

abstract class Base2 : ComponentActivity() {
    override fun onCreate(b: Bundle?) { enableEdgeToEdge(); super.onCreate(b); window.isNavigationBarContrastEnforced = false; speak(resources.configuration); secure() }
    override fun onConfigurationChanged(c: Configuration) { super.onConfigurationChanged(c); speak(c) }
    override fun onPictureInPictureModeChanged(p: Boolean, c: Configuration) { super.onPictureInPictureModeChanged(p, c); inPip.value = p }
}

class MainActivity : Base2() {
    private val m: Model by viewModels()
    private var left = 0L
    private var locked by mutableStateOf(false)

    override fun onCreate(b: Bundle?) {
        super.onCreate(b)
        if (b == null) locked = (application as App).prefs.getBoolean("kilit", false)
        else locked = b.getBoolean("kilitli")
        setContent { Shell(m, locked) { locked = false } }
    }
    override fun onSaveInstanceState(o: Bundle) { super.onSaveInstanceState(o); o.putBoolean("kilitli", locked) }
    override fun onStop() {
        super.onStop()
        left = SystemClock.elapsedRealtime()
        m.unlocked = false
        m.front = false
    }
    override fun onStart() {
        super.onStart()
        m.front = true
        // Paylaşım ve izin pencerelerinden dönüşte yeniden sormamak için kısa bir süre tanınır.
        if (left > 0 && SystemClock.elapsedRealtime() - left > 30_000 && (application as App).prefs.getBoolean("kilit", false)) locked = true
        m.checkAccess()
    }
}

@Composable
private fun Shell(m: Model, locked: Boolean, open: () -> Unit) {
    val dark = when (themeChoice) { 1 -> false; 2 -> true; else -> isSystemInDarkTheme() }
    val act = LocalActivity.current!!
    LaunchedEffect(secureTick) { act.secure() }
    // Üstteki sayfa kendi koyu rengiyle geliyorsa saat ve pil simgeleri açık renk olur. Tek yerden belirlenir:
    // alttaki sayfa bellekten kalkarken üsttekinin rengini bozmasın.
    val night = dark || !locked && m.access != Access.NONE && when (m.stack.lastOrNull()) { is Page.View, is Page.Edit, is Page.Trim, is Page.Slides -> true; else -> false }
    LaunchedEffect(night) {
        val f = android.view.WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS or android.view.WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS
        act.window.insetsController?.setSystemBarsAppearance(if (night) 0 else f, f)
    }
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.StartIntentSenderForResult()) { m.answered(it.resultCode == Activity.RESULT_OK) }
    DisposableEffect(Unit) { m.ask = { ask.launch(IntentSenderRequest.Builder(it.intentSender).build()) }; onDispose { m.ask = null } }
    BetterTheme(dark) {
        Box(Modifier.fillMaxSize().background(Skin.now.bg)) {
            if (locked) { Locked(tr("Better kilitli", "Better is locked"), open); return@Box }
            if (m.access == Access.NONE) { Welcome(m); return@Box }
            androidx.activity.compose.ReportDrawnWhen { m.ready }
            Pages(m)
            Notes(m)
        }
    }
}

/** Ekrandaki bir katman. Sayfa yığından çıksa da kapanma hareketi bitene kadar çizilir. */
private class Slot(val page: Page, val n: Int, start: Float) {
    val x = Animatable(start)
    var out by mutableStateOf(false)
    /** Yandan kaymaz, yerinde belirir. */
    val fades = page is Page.Edit || page is Page.Trim || page is Page.Slides || page is Page.Collage
    val view = page is Page.View
}

/** Ana ekran ve üstüne açılan sayfalar: yeni sayfa sağdan gelir, alttaki biraz sola kayar; geri dönünce tersi olur. */
@Composable
private fun Pages(m: Model) {
    val scope = rememberCoroutineScope()
    val keep = rememberSaveableStateHolder()
    val slots = remember { mutableStateListOf<Slot>().apply { m.stack.forEachIndexed { i, p -> add(Slot(p, i, 1f)) } } }
    val now = m.stack.toList()
    LaunchedEffect(now) {
        for (p in now) {
            val old = slots.firstOrNull { it.page === p }
            val s = old ?: Slot(p, (slots.maxOfOrNull { it.n } ?: -1) + 1, if (p is Page.View) 1f else 0f).also { slots += it }
            if (old == null && !s.view || s.out) { s.out = false; scope.launch { s.x.animateTo(1f, spring(1f, 380f, .001f)) } }
        }
        for (s in slots.toList()) if (!s.out && now.none { it === s.page }) {
            s.out = true
            scope.launch {
                // Görüntüleyici kendi kapanma hareketini bitirip gelir.
                if (!s.view) s.x.animateTo(0f, spring(1f, 460f, .001f))
                if (s.out) { slots -= s; keep.removeState(s.n) }
            }
        }
    }
    val top = slots.lastOrNull { !it.out }
    // En üstteki, yerine oturmuş ve altını göstermeyen sayfanın altı çizilmez.
    val floor by remember { derivedStateOf { slots.indexOfLast { !it.out && !it.view && it.x.value == 1f && !it.x.isRunning } } }
    @Composable fun under(i: Int): Modifier {
        val above = slots.drop(i + 1).filter { !it.view && !it.fades }
        return Modifier.graphicsLayer { translationX = -size.width * .24f * (above.maxOfOrNull { it.x.value } ?: 0f) }.drawWithContent { drawContent(); val k = above.maxOfOrNull { it.x.value } ?: 0f; if (k > 0f) drawRect(Color.Black, alpha = .22f * k) }
    }
    // Ana ekran hep kalır: ızgara kaldığı yerde durur, önbelleği boşalmaz.
    Box(Modifier.graphicsLayer { alpha = if (floor >= 0) 0f else 1f }.then(under(-1)).then(covered(top != null))) { Home(m) }
    for ((i, s) in slots.withIndex()) if (i >= floor) key(s.n) {
        keep.SaveableStateProvider(s.n) {
            Box(
                Modifier.graphicsLayer {
                    val x = s.x.value
                    if (s.fades) { alpha = x.coerceIn(0f, 1f); scaleX = .94f + .06f * x; scaleY = scaleX } else if (!s.view) translationX = size.width * (1 - x)
                }.then(under(i)).then(covered(s !== top)),
            ) { Show(m, s.page) }
        }
    }
}

/** Üstü örtülen sayfa çizilmeye devam eder, ama ekran okuyucuya görünmez. */
private fun covered(on: Boolean) = if (on) Modifier.clearAndSetSemantics {} else Modifier

@Composable
private fun Show(m: Model, p: Page) = when (p) {
    is Page.Grid -> GridPage(m, p.src)
    is Page.View -> ViewPage(m, p)
    is Page.Edit -> EditPage(m, p.id)
    is Page.Trim -> TrimPage(m, p.id)
    is Page.Slides -> SlidesPage(m, p)
    is Page.Collage -> CollagePage(m, p.ids)
    Page.Similar -> SimilarPage(m)
    Page.Stickers -> StickersPage(m)
    Page.Settings -> SettingsPage(m)
    Page.Licenses -> LicensesPage(m)
}

/** Kısa bildirimler ve süren iş. */
@Composable
private fun BoxScope.Notes(m: Model) {
    val n = m.note
    LaunchedEffect(n) { if (n != null) { delay(2600 + n.length * 35L); m.note = null } }
    Column(Modifier.align(Alignment.BottomCenter).navigationBarsPadding().padding(16.dp).padding(bottom = 84.dp).widthIn(max = 460.dp), Arrangement.spacedBy(8.dp), Alignment.CenterHorizontally) {
        m.work?.let { (t, p) ->
            Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(20.dp)).background(Color(0xF22A2A2E)).padding(start = 18.dp, end = 6.dp), verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f).padding(vertical = 12.dp)) {
                    T("$t  %${(p * 100).toInt()}", 14.sp, 600, Color.White)
                    Box(Modifier.padding(top = 8.dp).fillMaxWidth().height(4.dp).clip(CircleShape).background(Color(0x33FFFFFF))) { Box(Modifier.fillMaxWidth(p.coerceIn(0f, 1f)).fillMaxHeight().background(Color(0xFF4DA3FF))) }
                }
                IconBtn(Ic.x, tr("Durdur", "Stop"), color = Color.White) { m.stopWork() }
            }
        }
        AnimatedVisibility(n != null, enter = fadeIn() + slideInVertically { it / 2 }, exit = fadeOut()) {
            var t by remember { mutableStateOf("") }
            if (n != null) t = n
            T(t, 14.sp, 600, Color.White, Modifier.clip(RoundedCornerShape(20.dp)).background(Color(0xF22A2A2E)).padding(18.dp, 12.dp).semantics { liveRegion = LiveRegionMode.Polite })
        }
    }
}

@Composable
private fun Welcome(m: Model) {
    val c = LocalContext.current
    var no by remember { mutableStateOf(false) }
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) { m.checkAccess(); no = m.access == Access.NONE }
    Empty(Ic.images, tr("Better'a hoş geldiniz", "Welcome to Better"), tr("Galerinizi göstermek için fotoğraf ve video izni gerekiyor. Better'ın internet izni yoktur; fotoğraflarınızı hiçbir yere gönderemez.", "Better needs access to your photos and videos to show your gallery. It has no internet permission, so it cannot send them anywhere.")) {
        Pill(if (no) tr("Ayarlardan izin ver", "Allow in settings") else tr("İzin ver", "Allow access"), main = true) {
            if (no) runCatching { c.startActivity(Intent(android.provider.Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", c.packageName, null))) }
            else ask.launch(
                when {
                    Build.VERSION.SDK_INT >= 34 -> arrayOf(Manifest.permission.READ_MEDIA_IMAGES, Manifest.permission.READ_MEDIA_VIDEO, Manifest.permission.READ_MEDIA_VISUAL_USER_SELECTED, Manifest.permission.ACCESS_MEDIA_LOCATION)
                    Build.VERSION.SDK_INT == 33 -> arrayOf(Manifest.permission.READ_MEDIA_IMAGES, Manifest.permission.READ_MEDIA_VIDEO, Manifest.permission.ACCESS_MEDIA_LOCATION)
                    else -> arrayOf(Manifest.permission.READ_EXTERNAL_STORAGE, Manifest.permission.ACCESS_MEDIA_LOCATION)
                },
            )
        }
    }
}
