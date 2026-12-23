# Better manual

[Türkçe](BENIOKU.md)

## Install, update, remove

Open `Better-Kurulum-1.6.0.exe` and choose **Install**. Better is added to the Start menu and to the Windows **Open with** list. You can install a newer version over the old one.

**Updates:** Settings → Update → **Check for updates**. The new version is downloaded and verified, and it is installed only when you confirm. Daily automatic checks are available and off by default. Copies used without installing only tell you about a new version.

**Remove:** Windows Settings → Apps → Installed apps → Better.

**Open files with a double-click:** right-click a file → **Open with** → **Choose another app** → **Better** → **Always**. Windows leaves this choice to you.

## Shortcuts

| Key | Action |
| --- | --- |
| Ctrl+H | Media center |
| Ctrl+O, Ctrl+U | Open file, open address or list |
| ← → | Previous / next (5 seconds in video) |
| G | Show all files |
| I, E, D, M, T | Photos: info, edit, draw, mark up, tools for the file type |
| [ ], X | While drawing: thickness, eraser |
| F | Full screen |
| Ctrl+T | Always on top |
| Tab, Shift+Tab, F6 | Move between controls; Enter or Space activates, arrows adjust sliders |
| F2 | Rename |
| F7, F8 | Move or copy to a folder |
| Del, Ctrl+Z | Recycle Bin, undo |
| Ctrl+0…5 | Rate |
| K | Compare two photos side by side (Tab switches side) |
| Ctrl+P | Print a photo or PDF |
| Ctrl+G, W | PDF: go to page, fit width |
| S, Q, E, D | Music: lyrics, queue, sound, tags |
| F1 | All shortcuts |

In the grid, select files with the check mark on a photo or the Insert key. The bar at the bottom then rates, renames, moves, copies, converts or deletes the selection.

## Drawing (D)

- **Brushes:** pen, pencil, calligraphy, highlighter, airbrush, neon and eraser. Each brush remembers its own thickness and opacity.
- **Pressure pens:** pressure changes thickness and opacity, and the eraser end of the pen is recognized.
- **Color:** 24 ready colors, your own color, or one picked from the photo.
- **Shapes:** line, arrow, rectangle and ellipse. Hold Shift for a square, a circle or a 45-degree line. Mirror drawing and a stabilizer are available.
- **Layers:** up to 8, with order, opacity and visibility. The eraser only affects the selected layer, never the photo.
- Ctrl+drag moves the photo and the wheel zooms. **Save a copy** writes the drawing into a new file at full resolution; the original stays unchanged.

## Good to know

- Edits and conversions are saved as copies and cannot replace the original. Only "save direction without loss" and saving music tags or loudness change the original file.
- Copies are converted to sRGB. The shooting information, including any location, is kept in JPEG, PNG and WebP copies, also by quick conversion and size reduction. You can turn that off under Edit. Pages that batch conversion makes from a TIFF carry the document's information too. TIFF, BMP and HEIC copies, saved video frames and pages extracted one by one carry none.
- Moving or renaming a photo also moves its `.xmp` and `.aae` edit files and the other half of a RAW+JPEG (or HEIC) pair with the same name. Deleting and copying apply only to the files you select.
- If you close Better during a move, it waits at most 5 seconds for the task to stop. If the task takes longer, no files are lost, but the ratings and watch history of files already moved may stay with the old location.
- Batch conversion writes every page of a PDF, comic or TIFF to a separate folder. Only the first frame of an animated image is converted.
- Deleted files go to the Recycle Bin. On drives without one (network, some USB sticks) Windows asks before deleting permanently.
- CBR comics have not been tested with real files.
- Ratings are kept in Better's own settings folder. They are not written into the files, so other programs do not see them.
- HEIC, HEVC and RAW development use the Windows codec packages ("HEIF Image Extensions", "Raw Image Extension"). RAW previews do not need them.
- PDF pages are drawn by Windows. Selecting text, search, links and forms are not available. Passwords are not stored.
- HDR images are shown on a standard-range screen with an exposure control. Real HDR output is not available.
- Removing personal info from an Ultra HDR photo (JPEG) also removes its HDR gain map, because the map is a second image appended to the file. The copy looks standard-range on every screen; the original is not changed.
- Settings are in `%APPDATA%\Better`. Better connects only to addresses you open, to channel logos in your lists, and to GitHub when checking for updates. "Open location on map" sends the location to openstreetmap.org in your browser.
