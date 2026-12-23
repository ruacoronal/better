package io.github.ruacoronal.better

import android.content.Context
import android.net.Uri
import android.view.TextureView
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.annotation.OptIn
import androidx.compose.foundation.*
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.*
import androidx.compose.runtime.*
import androidx.compose.ui.*
import androidx.compose.ui.draw.*
import androidx.compose.ui.graphics.*
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.*
import androidx.compose.ui.semantics.*
import androidx.compose.ui.unit.*
import androidx.compose.ui.viewinterop.AndroidView
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import androidx.media3.common.*
import androidx.media3.common.text.CueGroup
import androidx.media3.common.util.UnstableApi
import androidx.media3.effect.Presentation
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.transformer.Composition
import androidx.media3.transformer.EditedMediaItem
import androidx.media3.transformer.Effects
import androidx.media3.transformer.ExportException
import androidx.media3.transformer.ExportResult
import androidx.media3.transformer.ProgressHolder
import androidx.media3.transformer.Transformer
import androidx.media3.ui.SubtitleView
import kotlinx.coroutines.*
import java.io.File
import kotlin.math.abs

/** Görüntüleyicinin tek oynatıcısı: sayfa değişince aynı oynatıcı yeni videoya geçer. */
@Stable
class Play(private val c: Context, private val m: Model) {
    var exo by mutableStateOf<ExoPlayer?>(null)
        private set
    var id by mutableLongStateOf(0L)
        private set
    var playing by mutableStateOf(false)
        private set
    var shown by mutableStateOf(false)
        private set
    var pos by mutableLongStateOf(0L)
    var dur by mutableLongStateOf(0L)
        private set
    var muted by mutableStateOf(m.prefs.getBoolean("sessiz", false))
        private set
    var speed by mutableFloatStateOf(1f)
        private set
    var loop by mutableStateOf(m.prefs.getBoolean("tekrar", false))
        private set
    var error by mutableStateOf<String?>(null)
        private set
    var cues by mutableStateOf<CueGroup?>(null)
        private set
    var tracks by mutableStateOf<Tracks?>(null)
        private set
    var uri: Uri = Uri.EMPTY
        private set
    /** İki dokunuşla atlamanın ekrandaki yazısı. */
    var hop by mutableStateOf("")

    private val ear = object : Player.Listener {
        override fun onIsPlayingChanged(p: Boolean) { playing = p }
        override fun onRenderedFirstFrame() { shown = true }
        override fun onCues(g: CueGroup) { cues = g }
        override fun onTracksChanged(t: Tracks) { tracks = t }
        override fun onPlaybackStateChanged(s: Int) { exo?.let { if (it.duration > 0) dur = it.duration } }
        override fun onPlayerError(e: PlaybackException) {
            error = when (e.errorCode) {
                PlaybackException.ERROR_CODE_DECODING_FORMAT_UNSUPPORTED, PlaybackException.ERROR_CODE_DECODER_INIT_FAILED, PlaybackException.ERROR_CODE_DECODING_FORMAT_EXCEEDS_CAPABILITIES -> tr("Telefonunuz bu video türünü çözemiyor.", "Your phone cannot decode this type of video.")
                PlaybackException.ERROR_CODE_IO_FILE_NOT_FOUND -> tr("Dosya artık yerinde değil.", "The file is no longer there.")
                else -> tr("Video açılamadı.", "Could not open this video.")
            }
        }
    }

    fun open(s: Shot) = open(s.uri, s.id, s.dur)
    fun open(u: Uri, key: Long, length: Long) {
        if (id == key && exo != null) return
        val p = exo ?: ExoPlayer.Builder(c).setSeekBackIncrementMs(10_000).setSeekForwardIncrementMs(10_000).build().also {
            it.setAudioAttributes(AudioAttributes.Builder().setUsage(C.USAGE_MEDIA).setContentType(C.AUDIO_CONTENT_TYPE_MOVIE).build(), true)
            it.setHandleAudioBecomingNoisy(true)
            it.addListener(ear)
            exo = it
        }
        id = key; uri = u; shown = false; error = null; cues = null; pos = 0; dur = length; speed = 1f
        p.setMediaItem(MediaItem.fromUri(u))
        p.repeatMode = if (loop) Player.REPEAT_MODE_ONE else Player.REPEAT_MODE_OFF
        p.volume = if (muted) 0f else 1f
        p.setPlaybackSpeed(1f)
        p.playWhenReady = m.prefs.getBoolean("oto", true)
        p.prepare()
    }
    fun toggle() { val p = exo ?: return; if (p.isPlaying) p.pause() else { if (p.playbackState == Player.STATE_ENDED) p.seekTo(0); p.play() } }
    fun pause() { exo?.pause() }
    fun seek(ms: Long) { val t = ms.coerceIn(0, maxOf(0, dur)); pos = t; exo?.seekTo(t) }
    fun jump(x: Float, w: Float): Boolean {
        if (exo == null || w <= 0) return false
        val d = if (x < w * 0.35f) -10_000L else if (x > w * 0.65f) 10_000L else return run { toggle(); true }
        seek((exo?.currentPosition ?: 0) + d)
        hop = if (d < 0) "−10" else "+10"
        return true
    }
    fun mute() { muted = !muted; exo?.volume = if (muted) 0f else 1f }
    fun repeat(on: Boolean) { loop = on; exo?.repeatMode = if (on) Player.REPEAT_MODE_ONE else Player.REPEAT_MODE_OFF }
    fun rate(v: Float) { speed = v; exo?.setPlaybackSpeed(v) }
    fun choose(g: Tracks.Group?, type: Int) {
        val p = exo ?: return
        p.trackSelectionParameters = p.trackSelectionParameters.buildUpon().setTrackTypeDisabled(type, g == null).clearOverridesOfType(type)
            .apply { if (g != null) addOverride(TrackSelectionOverride(g.mediaTrackGroup, 0)) }.build()
    }
    fun subtitle(u: Uri, name: String) {
        val p = exo ?: return
        val mime = when (name.substringAfterLast('.').lowercase()) { "vtt" -> MimeTypes.TEXT_VTT; "ssa", "ass" -> MimeTypes.TEXT_SSA; "ttml", "xml" -> MimeTypes.APPLICATION_TTML; else -> MimeTypes.APPLICATION_SUBRIP }
        val at = p.currentPosition
        val sub = MediaItem.SubtitleConfiguration.Builder(u).setMimeType(mime).setLabel(name).setSelectionFlags(C.SELECTION_FLAG_DEFAULT).build()
        p.setMediaItem(MediaItem.Builder().setUri(uri).setSubtitleConfigurations(listOf(sub)).build(), at)
        p.trackSelectionParameters = p.trackSelectionParameters.buildUpon().setTrackTypeDisabled(C.TRACK_TYPE_TEXT, false).build()
        p.prepare()
    }
    fun release() { exo?.removeListener(ear); exo?.release(); exo = null; id = 0; playing = false; shown = false; tracks = null; cues = null; error = null }
}

@Composable
fun rememberPlayer(m: Model): Play {
    val c = LocalContext.current
    val p = remember { Play(c.applicationContext, m) }
    DisposableEffect(Unit) { onDispose { p.release() } }
    val on = LocalView.current
    DisposableEffect(p.playing) { on.keepScreenOn = p.playing; nowPlaying.value = p.playing; onDispose { on.keepScreenOn = false; nowPlaying.value = false } }
    LifecycleEventEffect(Lifecycle.Event.ON_STOP) { p.pause() }
    LaunchedEffect(p.playing) { while (isActive) { p.exo?.let { p.pos = it.currentPosition }; if (!p.playing) break; delay(100) } }
    return p
}

@OptIn(UnstableApi::class)
@Composable
fun VideoPane(p: Play, s: Shot, here: Boolean, m: Model) {
    LaunchedEffect(here, s.id) { if (here) p.open(s) }
    if (!here || p.id != s.id) return
    val x = p.exo ?: return
    Surface(x, s.w, s.h, p.shown)
    val g = p.cues
    if (g != null && g.cues.isNotEmpty()) AndroidView({ SubtitleView(it).apply { setUserDefaultStyle(); setUserDefaultTextSize() } }, Modifier.fillMaxSize().padding(bottom = 24.dp)) { it.setCues(g.cues) }
    p.error?.let { T(it, 15.sp, 600, Color.White, Modifier.padding(32.dp).clip(RoundedCornerShape(16.dp)).background(Color(0xCC000000)).padding(16.dp).semantics { liveRegion = LiveRegionMode.Polite }) }
    if (p.hop.isNotEmpty()) {
        LaunchedEffect(p.hop, p.pos / 5000) { delay(500); p.hop = "" }
        T(p.hop + tr(" sn", " s"), 22.sp, 700, Color.White, Modifier.clip(CircleShape).background(Color(0x99000000)).padding(20.dp, 10.dp))
    }
}

@Composable
fun Surface(x: Player, w: Int, h: Int, shown: Boolean) {
    AndroidView(
        { TextureView(it) },
        Modifier.then(if (w > 0 && h > 0) Modifier.aspectRatio(w.toFloat() / h) else Modifier.fillMaxSize()).graphicsLayer { alpha = if (shown) 1f else 0f },
        onRelease = { x.clearVideoTextureView(it) },
    ) { x.setVideoTextureView(it) }
}

@Composable
fun VideoBar(p: Play, s: Shot, sheet: (String) -> Unit) = CompositionLocalProvider(Skin.local provides DARK) {
    var drag by remember { mutableStateOf<Float?>(null) }
    val d = maxOf(p.dur, 1L)
    val at = drag?.let { (it * d).toLong() } ?: p.pos
    val w = Color.White
    Column(Modifier.widthIn(max = 720.dp).fillMaxWidth().padding(horizontal = 14.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            IconBtn(if (p.playing) Ic.pause else Ic.play, if (p.playing) tr("Duraklat", "Pause") else tr("Oynat", "Play"), color = w, fill = true) { p.toggle() }
            T(clock(at), 13.sp, 600, w)
            Bar((at.toFloat() / d).coerceIn(0f, 1f), 0f..1f, tr("Konum", "Position"), clock(at), Modifier.weight(1f).padding(horizontal = 8.dp), { drag?.let { p.seek((it * d).toLong()) }; drag = null }) { drag = it; if (abs(it * d - p.pos) > d / 60f) p.seek((it * d).toLong()) }
            T(clock(p.dur), 13.sp, 600, w)
            IconBtn(if (p.muted) Ic.speakerSlash else Ic.speakerHigh, if (p.muted) tr("Sesi aç", "Unmute") else tr("Sesi kapat", "Mute"), color = w) { p.mute() }
            IconBtn(Ic.gauge, tr("Video seçenekleri", "Video options"), color = if (p.speed != 1f) Color(0xFF4DA3FF) else w) { sheet("video") }
        }
    }
}

@kotlin.OptIn(ExperimentalLayoutApi::class)
@Composable
fun VideoSheet(p: Play, m: Model, close: () -> Unit) = Sheet(close) {
    val c = LocalContext.current
    val s = m.find(p.id)
    val pick = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { u -> if (u != null) { p.subtitle(u, docName(c, u)); close() } }
    Column(Modifier.verticalScroll(rememberScrollState())) {
        T(tr("Hız", "Speed"), 16.sp, 700)
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) { for (v in listOf(.25f, .5f, 1f, 1.25f, 1.5f, 2f, 3f)) Pill(("$v").removeSuffix(".0") + "×", chosen = p.speed == v) { p.rate(v) } }
        val t = p.tracks?.groups ?: emptyList<Tracks.Group>()
        val a = t.filter { it.type == C.TRACK_TYPE_AUDIO && it.isSupported }
        if (a.size > 1) {
            T(tr("Ses", "Audio"), 16.sp, 700, modifier = Modifier.padding(top = 10.dp))
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) { a.forEachIndexed { i, g -> Pill(name(g, i), chosen = g.isSelected) { p.choose(g, C.TRACK_TYPE_AUDIO) } } }
        }
        T(tr("Altyazı", "Subtitles"), 16.sp, 700, modifier = Modifier.padding(top = 10.dp))
        val q = t.filter { it.type == C.TRACK_TYPE_TEXT && it.isSupported }
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            if (q.isNotEmpty()) Pill(tr("Kapalı", "Off"), chosen = q.none { it.isSelected }) { p.choose(null, C.TRACK_TYPE_TEXT) }
            q.forEachIndexed { i, g -> Pill(name(g, i), chosen = g.isSelected) { p.choose(g, C.TRACK_TYPE_TEXT) } }
            Pill(tr("Dosyadan…", "From file…"), icon = Ic.subtitles) { runCatching { pick.launch(arrayOf("application/x-subrip", "text/*", "application/octet-stream", "application/ttml+xml")) } }
        }
        Spacer(Modifier.height(10.dp))
        Card {
            Toggle(tr("Tekrarla", "Loop"), icon = Ic.repeat, on = p.loop) { p.repeat(it) }
            if (s != null) Line(tr("Bu kareyi fotoğraf olarak kaydet", "Save this frame as a photo"), clock(p.pos), Ic.camera) { m.frame(s, p.pos); close() }
            Line(tr("Küçük pencerede izle", "Picture in picture"), icon = Ic.pictureInPicture) { close(); enterPip(c, s?.w ?: 16, s?.h ?: 9) }
        }
    }
}

private fun name(g: Tracks.Group, i: Int): String {
    val f = g.getTrackFormat(0)
    return f.label ?: f.language?.takeIf { it != "und" }?.let { java.util.Locale.forLanguageTag(it).getDisplayLanguage(lang).replaceFirstChar { c -> c.titlecase(lang) } } ?: (tr("Parça", "Track") + " " + (i + 1))
}

fun docName(c: Context, u: Uri): String = runCatching { c.contentResolver.query(u, arrayOf(android.provider.OpenableColumns.DISPLAY_NAME), null, null, null)?.use { if (it.moveToFirst()) it.getString(0) else null } }.getOrNull() ?: u.lastPathSegment ?: ""

// ---- Kesme ----

/** Videonun bir bölümünü yeni dosya olarak kaydeder. */
@OptIn(UnstableApi::class)
@Composable
fun TrimPage(m: Model, id: Long) = CompositionLocalProvider(Skin.local provides DARK) { TrimBody(m, id) }

@kotlin.OptIn(ExperimentalLayoutApi::class)
@Composable
private fun TrimBody(m: Model, id: Long) {
    val s = m.find(id) ?: return LaunchedEffect(Unit) { m.stack.lastOrNull { it is Page.Trim && it.id == id }?.let(m::drop) }.let { }
    val c = LocalContext.current
    val p = rememberPlayer(m)
    var a by remember { mutableFloatStateOf(0f) }
    var b by remember { mutableFloatStateOf(1f) }
    var mute by remember { mutableStateOf(false) }
    var small by remember { mutableIntStateOf(0) }
    BackHandler { m.back() }
    ImmersiveBars(true)
    LaunchedEffect(Unit) { p.open(s) }
    val d = maxOf(p.dur, 1L)
    // Oynatma seçilen bölümün içinde kalır.
    LaunchedEffect(p.pos, a, b) { if (p.playing && (p.pos > b * d || p.pos < a * d - 400)) p.seek((a * d).toLong()) }
    val frames by produceState<List<Bitmap2>>(emptyList()) { withContext(Dispatchers.IO) { strip(c, s) { value = it } } }
    Column(Modifier.fillMaxSize().background(Color.Black).systemBarsPadding().padding(horizontal = 12.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            IconBtn(Ic.x, tr("Vazgeç", "Cancel"), color = Color.White) { m.back() }
            T(tr("Videoyu kes", "Trim video"), 18.sp, 700, Color.White, Modifier.weight(1f).semantics { heading() })
            Pill(tr("Kopyayı kaydet", "Save copy"), main = true, on = (b - a) * d >= 300 && m.work == null) { p.pause(); m.trim(s, (a * d).toLong(), (b * d).toLong(), mute, small); m.back() }
        }
        Box(Modifier.weight(1f).fillMaxWidth().press(tr("Oynat ya da duraklat", "Play or pause")) { p.toggle() }, Alignment.Center) {
            p.exo?.let { Surface(it, s.w, s.h, p.shown) }
            if (!p.playing) Box(Modifier.clip(CircleShape).background(Color(0x80000000)).padding(18.dp)) { Icon(Ic.play, 34.dp, Color.White, true) }
        }
        T(clock((a * d).toLong()) + " – " + clock((b * d).toLong()) + "   (" + clock(((b - a) * d).toLong()) + ")", 15.sp, 600, Color.White, Modifier.align(Alignment.CenterHorizontally).padding(8.dp))
        BoxWithConstraints(Modifier.fillMaxWidth().padding(horizontal = 14.dp).height(60.dp)) {
            val w = with(LocalDensity.current) { maxWidth.toPx() }
            Row(Modifier.fillMaxSize().clip(RoundedCornerShape(10.dp)).background(Color(0xFF222226))) { for (f in frames) Image(f.b.asImageBitmap(), null, Modifier.weight(1f).fillMaxHeight(), contentScale = ContentScale.Crop) }
            Canvas(Modifier.fillMaxSize()) {
                drawRect(Color(0xA6000000), size = size.copy(width = a * size.width))
                drawRect(Color(0xA6000000), androidx.compose.ui.geometry.Offset(b * size.width, 0f), size.copy(width = (1 - b) * size.width))
                drawRoundRect(Color(0xFFFFD60A), androidx.compose.ui.geometry.Offset(a * size.width, 0f), size.copy(width = (b - a) * size.width), androidx.compose.ui.geometry.CornerRadius(10.dp.toPx()), style = androidx.compose.ui.graphics.drawscope.Stroke(3.dp.toPx()))
                val x = (p.pos.toFloat() / d).coerceIn(0f, 1f) * size.width
                drawLine(Color.White, androidx.compose.ui.geometry.Offset(x, 0f), androidx.compose.ui.geometry.Offset(x, size.height), 2.dp.toPx())
            }
            val gap = (300f / d).coerceAtMost(1f)
            for (left in listOf(true, false)) Box(
                Modifier.offset { IntOffset(((if (left) a else b) * w - 22.dp.toPx()).toInt(), 0) }.size(44.dp, 60.dp)
                    .pointerInput(d, w) { detectHorizontalDragGestures(onDragStart = { p.pause() }) { ch, x -> ch.consume(); if (left) { a = (a + x / w).coerceIn(0f, maxOf(0f, b - gap)); p.seek((a * d).toLong()) } else { b = (b + x / w).coerceIn(minOf(1f, a + gap), 1f); p.seek((b * d).toLong()) } } }
                    .semantics {
                        contentDescription = if (left) tr("Başlangıç", "Start") else tr("Bitiş", "End")
                        val v = if (left) a else b
                        stateDescription = clock((v * d).toLong())
                        progressBarRangeInfo = ProgressBarRangeInfo(v, 0f..1f)
                        setProgress { t -> if (left) a = t.coerceIn(0f, maxOf(0f, b - gap)) else b = t.coerceIn(minOf(1f, a + gap), 1f); true }
                    },
                Alignment.Center,
            ) { Box(Modifier.size(8.dp, 34.dp).clip(CircleShape).background(Color(0xFFFFD60A))) }
        }
        Row(Modifier.padding(vertical = 10.dp).horizontalScroll(rememberScrollState()), Arrangement.spacedBy(8.dp)) {
            CompositionLocalProvider(Skin.local provides DARK) {
                Pill(tr("Sessiz", "No sound"), icon = Ic.speakerSlash, chosen = mute) { mute = !mute }
                for ((k, n) in listOf(0 to tr("Özgün boyut", "Original size"), 1080 to "1080p", 720 to "720p", 480 to "480p")) if (k == 0 || minOf(s.w, s.h) > k) Pill(n, chosen = small == k) { small = k }
            }
        }
    }
}

class Bitmap2(val b: android.graphics.Bitmap)

private suspend fun strip(c: Context, s: Shot, tell: (List<Bitmap2>) -> Unit) = coroutineScope {
    val r = android.media.MediaMetadataRetriever()
    try {
        r.setDataSource(c, s.uri)
        val out = ArrayList<Bitmap2>()
        for (i in 0 until 9) {
            if (!isActive) break
            r.getScaledFrameAtTime(s.dur * 1000 * (2 * i + 1) / 18, android.media.MediaMetadataRetriever.OPTION_CLOSEST_SYNC, 160, 160)?.let { out += Bitmap2(it); tell(out.toList()) }
        }
    } catch (_: RuntimeException) {
        // Kare okunamazsa şerit boş kalır; kesme yine çalışır.
    } finally { r.release() }
}

fun Model.frame(s: Shot, ms: Long) = run(tr("Kare kaydediliyor", "Saving frame")) {
    val c = getApplication<App>()
    val b = android.media.MediaMetadataRetriever().use { it.setDataSource(c, s.uri); it.getFrameAtTime(ms * 1000, android.media.MediaMetadataRetriever.OPTION_CLOSEST) } ?: throw java.io.IOException("frame")
    save(c, false, stem(s.name) + "-kare.jpg", if (s.dir.startsWith("Movies")) "Pictures/Better/" else s.dir, "image/jpeg", s.taken + ms) { u ->
        c.contentResolver.openOutputStream(u)!!.use { b.write(it, "image/jpeg", 95) }
        stampDate(c, u, s.taken + ms)
    }
    note = tr("Kare fotoğraflarınıza kaydedildi.", "Frame saved to your photos.")
}

/** Android çekim anını dosyanın içinden okur; içinde yoksa bugünü yazar. */
fun stampDate(c: Context, u: Uri, ms: Long) {
    c.contentResolver.openFileDescriptor(u, "rw")!!.use {
        val e = androidx.exifinterface.media.ExifInterface(it.fileDescriptor)
        val d = java.time.Instant.ofEpochMilli(ms).atZone(java.time.ZoneId.systemDefault())
        val t = d.format(java.time.format.DateTimeFormatter.ofPattern("yyyy:MM:dd HH:mm:ss", java.util.Locale.ROOT))
        e.setAttribute(androidx.exifinterface.media.ExifInterface.TAG_DATETIME_ORIGINAL, t)
        e.setAttribute(androidx.exifinterface.media.ExifInterface.TAG_DATETIME, t)
        e.setAttribute(androidx.exifinterface.media.ExifInterface.TAG_OFFSET_TIME_ORIGINAL, d.offset.id.let { z -> if (z == "Z") "+00:00" else z })
        e.saveAttributes()
    }
}

@OptIn(UnstableApi::class)
fun Model.trim(s: Shot, a: Long, b: Long, mute: Boolean, side: Int) = run(tr("Video kaydediliyor", "Saving video")) { tell ->
    val c = getApplication<App>()
    val f = File(c.cacheDir, "kes-" + System.currentTimeMillis() + ".mp4")
    try {
        withContext(Dispatchers.Main) {
            val done = CompletableDeferred<Unit>()
            val item = MediaItem.Builder().setUri(s.uri).setClippingConfiguration(MediaItem.ClippingConfiguration.Builder().setStartPositionMs(a).setEndPositionMs(b).build()).build()
            val e = EditedMediaItem.Builder(item).setRemoveAudio(mute).setEffects(if (side > 0) Effects(emptyList(), listOf(Presentation.createForShortSide(side))) else Effects.EMPTY).build()
            val t = Transformer.Builder(c).addListener(object : Transformer.Listener {
                override fun onCompleted(x: Composition, r: ExportResult) { done.complete(Unit) }
                override fun onError(x: Composition, r: ExportResult, e: ExportException) { done.completeExceptionally(e) }
            }).build()
            t.start(e, f.path)
            val h = ProgressHolder()
            try {
                while (done.isActive) { if (t.getProgress(h) == Transformer.PROGRESS_STATE_AVAILABLE) tell(h.progress / 100f); delay(200) }
                done.await()
            } catch (x: CancellationException) { t.cancel(); throw x }
        }
        save(c, true, stem(s.name) + "-kesit.mp4", s.dir, "video/mp4", s.taken) { u -> c.contentResolver.openOutputStream(u)!!.use { o -> f.inputStream().use { it.copyTo(o) } } }
        note = tr("Yeni video kaydedildi, özgün dosya değişmedi.", "New video saved; the original is unchanged.")
    } finally { f.delete() }
}
