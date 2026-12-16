# PDF Ranger

A desktop PDF arranger built with [GPUI](https://gpui.rs), inspired by [pdfarranger](https://github.com/pdfarranger/pdfarranger).

Import PDFs (and images), rearrange pages visually, split by column/row, crop, rotate, merge, and export a new PDF.

## Requirements

- Rust 1.85+ (edition 2024)
- macOS, Linux, or Windows with a GPU
- A native [PDFium](https://pdfium.googlesource.com/pdfium/) library for page thumbnails

## Setup

```bash
# Fetch a prebuilt PDFium dylib/so into vendor/pdfium/
./scripts/fetch-pdfium.sh

cargo run --release
```

If thumbnails fail to load, set `PDFIUM_DYNAMIC_LIB_PATH` to the directory containing `libpdfium.dylib` / `libpdfium.so` / `pdfium.dll`.

## Features

- Open / import PDF and common image formats
- Page thumbnail grid with multi-select (click, Shift, Cmd/Ctrl)
- Cut, Copy, Paste before / after, Paste as overlay / underlay
- Split by column, split by row, custom split dialog
- Rotate, delete, duplicate, reverse, swap odd/even
- Crop / hide margins, merge pages, blank pages
- Booklet impose / unimpose
- Zoom, undo / redo
- Drag-and-drop reorder and file drop import
- Save / Save As / export selection via `lopdf`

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

## Architecture

Pages are a virtual list of descriptors (source file + page index + crop/rotate), matching pdfarranger. Thumbnails come from PDFium; export rebuilds a PDF with `lopdf` using page order, `/Rotate`, and `/CropBox`.

## License

GPL-3.0-or-later (same spirit as pdfarranger).
