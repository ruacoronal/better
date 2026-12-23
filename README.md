<p align="center"><img src="varlik/simge.svg" width="112" alt="Better logo"></p>
<h1 align="center">Better</h1>
<p align="center">A fast photo, video and PDF viewer, music player and media center for Windows</p>
<p align="center"><a href="BENIOKU.md">Türkçe</a> · <a href="MANUAL.md">Manual</a></p>

![Media center](varlik/ekran.png)

## Download

Get `Better-Kurulum-1.6.0.exe` from the [latest release](../../releases/latest) and open it ("Kurulum" is Turkish for "setup"). It installs for your account only and does not ask for administrator rights. To use Better without installing, extract the zip file to a folder.

The program is not signed. If SmartScreen warns you, choose **More info → Run anyway**. Tested on Windows 11 (x64).

The interface is in English or Turkish. It follows the Windows display language, and you can change it in Settings → Appearance.

## Features

- **Photos:** JPEG, PNG, WebP, AVIF, JPEG XL, HEIC, SVG, EXR, HDR, PSD, RAW, XCF, EMF/WMF and more. Rotate, crop, export, print, compare side by side, rate, and convert many photos at once.
- **Editing:** free crop and leveling, curves, white balance, shadows and highlights, sharpening, noise reduction, spot and red-eye removal, presets and watermarks. Edits go into a copy; the original never changes.
- **Drawing and markup:** pressure-sensitive pen, pencil, calligraphy, highlighter, airbrush, neon and eraser with layers; arrows, text, numbers and blur or pixelation that cannot be undone from the copy.
- **Library:** timeline by capture date, albums, tags, search, and finding duplicate and similar photos.
- **PDF and comics:** page strip, text that stays sharp when zoomed, password support, CBZ (CBR is supported but has not been tested with real files).
- **Music:** MP3, FLAC, M4A, Opus, OGG, WAV and more. Covers, timed lyrics, play queue, equalizer, tag editing, cutting, converting and loudness measurement.
- **Video:** mpv-based player with subtitle settings, stream quality selection, lossless cutting, and conversion to GIF, MP3 and MP4.
- **Playlists:** M3U, M3U8, PLS and XSPF with groups, search and channel logos.
- **File management:** rename, move, copy and delete, with undo.
- **Accessibility:** full keyboard use, screen reader support through UI Automation, high contrast and reduced motion.
- **Updates:** checked from Settings; downloads are verified with SHA-256.
- **Media center:** frosted glass interface in light and dark; mouse, keyboard and gamepad.

HEIC and HEVC need the codec packages from Microsoft. DRM-protected streams do not open.

Shortcuts and details: [MANUAL.md](MANUAL.md)

## Android

The native Android gallery (Kotlin, Jetpack Compose, Android 11+) is in the [android](android/BENIOKU.md) folder. `Better-Android-1.1.0.apk` (64-bit ARM phones) is attached to the [Android 1.1.0 release](../../releases/tag/android-v1.1.0). It has only been tested on an emulator and is signed with a temporary test key: a later version with a permanent key will need a reinstall.

## Building

You need Rust (`x86_64-pc-windows-gnu`), Python 3, and `libmpv-2.dll` from the LGPL `mpv-dev` package at [mpv-winbuild](https://github.com/zhongfly/mpv-winbuild).

```
python paketle.py path\to\libmpv-2.dll
```

The output goes to the `dagitim` folder. The version is read from `Cargo.toml`. Run the tests with `cargo test --release`; small sample files are in `testler/ornek`. `testler/pencere.py` runs end-to-end checks in a hidden window.

Changes: [CHANGELOG.md](CHANGELOG.md)

## Components

[mpv](https://mpv.io) and [FFmpeg](https://ffmpeg.org) (LGPL 2.1+, separate DLL), [Inter](https://rsms.me/inter/) (OFL 1.1), [Phosphor Icons](https://phosphoricons.com) (MIT). The licenses of the Rust libraries are in the `lisanslar` folder of the installation.

## License

Better's own code is under the [MIT](LICENSE) license. The components above are distributed under their own licenses.
