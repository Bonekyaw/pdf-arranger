# PDFium library

PDF Ranger loads a native PDFium dynamic library at runtime for page thumbnails.

## macOS

1. Download a prebuilt macOS package from [bblanchon/pdfium-binaries](https://github.com/bblanchon/pdfium-binaries/releases) (e.g. `pdfium-mac-arm64.tgz` or `pdfium-mac-x64.tgz`).
2. Extract so this folder contains `libpdfium.dylib` (or place it under `lib/`).
3. Or run from the project root:

```bash
./scripts/fetch-pdfium.sh
```

## Linux

Download the matching Linux tarball and place `libpdfium.so` here.

## Windows

Place `pdfium.dll` here.
