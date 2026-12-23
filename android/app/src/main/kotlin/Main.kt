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
import androidx.compose.animation.core.tween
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
import kotlinx.coroutines.withContext

var themeChoice by mutableIntStateOf(0)
val inPip = mutableStateOf(false)
val nowPlaying = mutableStateOf(false)
private var secureTick by mutableIntStateOf(0)
fun secureChanged() { secureTick++ }

class App : Application(), SingletonImageLoader.Factory {
    val db by lazy { base(this) }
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
    }
    override fun onStart() {
        super.onStart()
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
    LaunchedEffect(dark) {
        val f = android.view.WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS or android.view.WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS
        act.window.insetsController?.setSystemBarsAppearance(if (dark) 0 else f, f)
    }
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.StartIntentSenderForResult()) { m.answered(it.resultCode == Activity.RESULT_OK) }
    DisposableEffect(Unit) { m.ask = { ask.launch(IntentSenderRequest.Builder(it.intentSender).build()) }; onDispose { m.ask = null } }
    BetterTheme(dark) {
        Box(Modifier.fillMaxSize().background(Skin.now.bg)) {
            if (locked) { Locked(tr("Better kilitli", "Better is locked"), open); return@Box }
            if (m.access == Access.NONE) { Welcome(m); return@Box }
            androidx.activity.compose.ReportDrawnWhen { m.ready }
            Box(covered(m.stack.isNotEmpty())) { Home(m) }
            // Üstteki ekran: her sayfa kendi yerini alır, geri dönünce ızgara kaldığı yerdedir.
            for ((i, p) in m.stack.withIndex()) {
                val top = i == m.stack.lastIndex
                val under = i == m.stack.lastIndex - 1 && m.stack.last() is Page.View
                if (top || under) key(i, p) {
                    val shown = remember { androidx.compose.animation.core.MutableTransitionState(false).apply { targetState = true } }
                    AnimatedVisibility(shown, enter = fadeIn(tween(150)) + scaleIn(tween(190), 0.96f), exit = ExitTransition.None) { Box(covered(!top)) { Show(m, p) } }
                }
            }
            Notes(m)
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
