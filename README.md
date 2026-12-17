# PDF Ranger

A desktop PDF arranger built with [GPUI](https://gpui.rs), inspired by [pdfarranger](https://github.com/pdfarranger/pdfarranger).

Import PDFs (and images), rearrange pages visually, split by column/row, crop, rotate, merge, auto-arrange with rules, and export a new PDF.

## Install from DMG (macOS Apple Silicon)

A packaged installer is built with `./scripts/package-macos-dmg.sh` (no Apple Developer account required).

1. Open `PDF-Ranger-1.4.0-macos-arm64.dmg` (from `dist/` or Downloads).
2. Drag **PDF Ranger** into **Applications**.
3. First launch: right-click the app → **Open** → **Open**  
   (Gatekeeper warns once because the build is ad-hoc signed, not notarized.)
4. Later launches work from Applications / Spotlight as usual.

The app is free to install and use with no account or login. This DMG is **arm64** (Apple Silicon) only. The window title shows the version (currently **1.4.0**).

To rebuild the DMG after code changes, bump `version` in `Cargo.toml` first (DMG name + app plist + in-app title all read from there), then:

```bash
./scripts/fetch-pdfium.sh   # once, if vendor/pdfium is missing
./scripts/package-macos-dmg.sh
```

## Requirements (from source)

- Rust 1.85+ (edition 2024)
- macOS, Linux, or Windows with a GPU
- A native [PDFium](https://pdfium.googlesource.com/pdfium/) library for page thumbnails

## Setup (from source)

```bash
# Fetch a prebuilt PDFium dylib/so into vendor/pdfium/
./scripts/fetch-pdfium.sh

cargo run --release
```

If thumbnails fail to load, set `PDFIUM_DYNAMIC_LIB_PATH` to the directory containing `libpdfium.dylib` / `libpdfium.so` / `pdfium.dll`.

## Usage guide

### Basics

1. **Open** a PDF (or images), or **Import** to append more pages.
2. Select pages in the grid (click, Shift-click, Cmd/Ctrl-click).
3. Rotate, split, crop, cut/copy/paste, or drag pages to reorder.
4. **Save** / **Save As** when the grid looks right.  
   Save As asks for export quality:
   - **Option 1 — High quality** — sharper, larger file  
   - **Option 2 — Smaller file** — lower resolution / JPEG quality  

Export matches what you see in the grid (including crops and rotations). Each Save writes the **current** grid — including edits made after Auto Arrange — then reloads that file so the next Save includes any further edits. Use **Undo** if a change goes wrong (undo history resets after a successful Save). Press **Help** in the toolbar for Burmese button descriptions.

### Crop

**Crop…** opens a dialog with **Left / Right / Top / Bottom** percent fields (0–49%). Click a field and type, or use **− / +**. Presets: **5% all**, **10% all**, **Reset**.

### Merge

Select **2+** pages → **Merge…** → choose **Side by side** (fold gutter in the middle for booklet printing) or **One above the other** → **Merge**.

### Auto Arrange

**Auto Arrange** applies a preset or a cycle of rules to every page in the open document and previews the result in the app. Nothing is written to disk until you Save / Save As.

Open it from the toolbar (**Auto Arrange**) or **Cmd/Ctrl+Shift+A**.

#### Booklet Sheets (default)

Default preset for print prep:

1. Reorders pages like the **Booklet** toolbar action (pads to a multiple of 4).
2. Merges each consecutive pair **side by side** (with a fold gutter) into one print sheet.

**Workflow:** Open source PDF → **Auto Arrange** (Booklet Sheets is already loaded) → **Run** → check the grid → **Save As**.

#### Unbooklet Sheets (reverse)

Restores a print-version PDF produced by Booklet Sheets back toward normal reading order:

1. Splits each print sheet into left / right halves.
2. Unimposes booklet order.

**Workflow:** Open the print-version PDF → **Auto Arrange** → **Unbooklet Sheets** → **Run** → check the grid → **Save As**.

#### How custom rules work

1. All open pages form a **queue** (front to back).
2. Rules cycle: **R1 → R2 → … → Rn → R1 → …** until the queue is empty.
3. Each rule **Take**s 1 (or more) page(s) into a temporary **scratch** list.
4. Steps run on scratch: rotate, split, keep/delete, emit, defer.
5. **Emit #n** — keep that scratch page at the current result position.  
   **Defer #n** — paste it after the last page (after any pages already deferred).
6. Emit/Defer indices are **stable** for the whole rule (`#1` / `#2` after a split do not renumber when you Emit or Defer the other half).
7. Click **Run (preview in app)**. Check the grid, then Save. Use **Undo** to revert the run.

If no rule exists yet, pressing a step button such as **Split Col** creates **Rule 1** automatically.

#### Built-in presets

| Button | Use when | What it does |
|--------|----------|----------------|
| **Booklet Sheets** | Prepare a print PDF (default) | Booklet order → merge pairs side-by-side |
| **Unbooklet Sheets** | Reverse a Booklet Sheets print PDF | Split each sheet → unimpose booklet order |
| **Load Example** / **Unbound Flip** | Unbound book scan: odd spreads upright, even spreads upside-down | Two cycling rules; emits front halves, defers backs, then **reverses** deferred |
| **Unbound L** | Every spread upright; keep **left** half in place | Split Col → Emit #1 → Defer #2 |
| **Unbound R** | Every spread upright; keep **right** half in place | Split Col → Emit #2 → Defer #1 |

#### Example rules (Unbound)

**1. Unbound Keep Right** (same as **Unbound R**)

Use for double-page scans that are already upright. Right halves stay in reading order; left halves move to the end.

| Step | Action |
|------|--------|
| 1 | Split Col ×2 |
| 2 | Emit #2 (right half stays here) |
| 3 | Defer #1 (left half → after last page) |

Take: **1**. One rule only (applies to every page).

**2. Unbound Keep Left** (same as **Unbound L**)

| Step | Action |
|------|--------|
| 1 | Split Col ×2 |
| 2 | Emit #1 |
| 3 | Defer #2 |

**3. Unbound Flip** (same as **Load Example**)

For flip-scanned unbound books (odd upright / even 180°).

**Rule 1 — Odd upright** (Take 1)

| Step | Action |
|------|--------|
| 1 | Split Col ×2 |
| 2 | Emit #2 |
| 3 | Defer #1 |

**Rule 2 — Even +180°** (Take 1)

| Step | Action |
|------|--------|
| 1 | Rot 180 |
| 2 | Split Col ×2 |
| 3 | Emit #2 |
| 4 | Defer #1 |

Deferred pages are reversed at the end so you get sequential fronts, then sequential backs (e.g. 3, 4, 5… then …31, 32, 33), not interleaved (3, 33, 5, 31).

**4. Portrait scan with sideways text**

If pages are portrait but content is rotated 90°:

| Step | Action |
|------|--------|
| 1 | Split Col ×2 (or Split Row, depending on gutter) |
| 2 | Rot 90 or Rot −90 to straighten |
| 3 | Emit / Defer as needed |

Build this with **+ Rule** and the step palette; save the set with **Save** inside Auto Arrange to reuse later.

#### Tips

- After **Split Col**, `#1` is left (or top after some rotations), `#2` is right (or bottom).
- Prefer **Emit #2** then **Defer #1** (or the reverse); both keep stable indices.
- If **Run** fails (e.g. not enough pages for Take), the grid is unchanged.
- Save rule sets from the Auto Arrange dialog; reload them from the saved-name list at the bottom.

## Features

- Open / import PDF and common image formats
- Page thumbnail grid with multi-select (click, Shift, Cmd/Ctrl)
- Cut, Copy, Paste before / after, Paste as overlay / underlay
- Split by column, split by row, custom split dialog
- Rotate, delete, duplicate, reverse, swap odd/even
- Crop / hide margins with per-side percent inputs
- Merge pages side-by-side (fold gutter) or stacked
- Booklet impose / unimpose
- Auto Arrange: **Booklet Sheets**, **Unbooklet Sheets**, Unbound presets, custom rules
- Zoom, undo / redo
- Drag-and-drop reorder and file drop import
- Save / Save As with High quality or Smaller file export

## Keyboard

| Shortcut | Action |
|----------|--------|
| Cmd/Ctrl+O | Open |
| Cmd/Ctrl+I | Import |
| Cmd/Ctrl+S | Save |
| Cmd/Ctrl+Shift+S | Save As |
| Cmd/Ctrl+Z / Y | Undo / Redo |
| Cmd/Ctrl+X / C / V | Cut / Copy / Paste after |
| Cmd/Ctrl+Shift+V | Paste before |
| Delete | Delete selection |
| Cmd/Ctrl+A | Select all |
| ← / → | Rotate left / right |
| Cmd/Ctrl+= / − | Zoom in / out |
| Cmd/Ctrl+Shift+A | Auto Arrange |
| Cmd/Ctrl+/ or F1 | Help guide |

## Architecture

Pages are a virtual list of descriptors (source file + page index + crop/rotate), matching pdfarranger. Thumbnails come from PDFium. Export rasterizes each workspace page (same crop/rotate pipeline as the grid) into a new PDF so Save As matches what you see.

## License

GPL-3.0-or-later (same spirit as pdfarranger).
