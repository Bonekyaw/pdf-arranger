use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result, bail};
use image::{Frame, RgbaImage};
use pdfium_render::prelude::*;
use smallvec::smallvec;
use uuid::Uuid;

use crate::model::{Page, Sides};

fn bind_pdfium() -> Result<Box<dyn PdfiumLibraryBindings>> {
    let candidates = pdfium_candidates();
    let mut errors = Vec::new();
    for path in &candidates {
        match Pdfium::bind_to_library(path) {
            Ok(b) => return Ok(b),
            Err(e) => errors.push(format!("{}: {e}", path.display())),
        }
    }
    match Pdfium::bind_to_system_library() {
        Ok(b) => Ok(b),
        Err(e) => {
            errors.push(format!("system: {e}"));
            bail!(
                "Could not load PDFium. Place libpdfium in vendor/pdfium/ (see scripts/fetch-pdfium.sh).\n{}",
                errors.join("\n")
            )
        }
    }
}

fn pdfium_candidates() -> Vec<PathBuf> {
    let mut paths = Vec::new();

    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            paths.push(dir.join("libpdfium.dylib"));
            paths.push(dir.join("libpdfium.so"));
            paths.push(dir.join("pdfium.dll"));
            paths.push(dir.join("pdfium").join("libpdfium.dylib"));
        }
    }

    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let vendor = manifest.join("vendor").join("pdfium");
    paths.push(vendor.join("libpdfium.dylib"));
    paths.push(vendor.join("lib").join("libpdfium.dylib"));
    paths.push(vendor.join("libpdfium.so"));
    paths.push(vendor.join("lib").join("libpdfium.so"));
    paths.push(vendor.join("pdfium.dll"));
    paths.push(vendor.join("lib").join("pdfium.dll"));

    if let Ok(p) = std::env::var("PDFIUM_DYNAMIC_LIB_PATH") {
        let dir = PathBuf::from(p);
        paths.push(dir.join("libpdfium.dylib"));
        paths.push(dir.join("libpdfium.so"));
        paths.push(dir.join("pdfium.dll"));
        paths.push(dir.clone());
    }

    paths
}

/// Locate and bind PDFium (smoke-test). Safe to call multiple times.
pub fn init_pdfium() -> Result<()> {
    let _ = bind_pdfium()?;
    Ok(())
}

#[derive(Debug, Clone, Hash, PartialEq, Eq)]
pub struct ThumbKey {
    pub source_id: Uuid,
    pub page_index: u32,
    pub angle: i32,
    pub crop: (u32, u32, u32, u32),
    pub max_edge: u32,
}

impl ThumbKey {
    pub fn from_page(page: &Page, max_edge: u32) -> Self {
        Self {
            source_id: page.source_id,
            page_index: page.page_index,
            angle: page.angle.rem_euclid(360),
            crop: sides_key(page.crop),
            max_edge,
        }
    }
}

fn sides_key(s: Sides) -> (u32, u32, u32, u32) {
    (
        (s.left * 10_000.0).round() as u32,
        (s.right * 10_000.0).round() as u32,
        (s.top * 10_000.0).round() as u32,
        (s.bottom * 10_000.0).round() as u32,
    )
}

/// Render a workspace page the same way the grid does: PDFium (honors source
/// `/Rotate`), then crop in display space, then `page.angle`.
pub fn render_page_rgb(pdf_path: &Path, page: &Page, max_edge: u32) -> Result<image::RgbImage> {
    let dynamic = render_page_dynamic(pdf_path, page, max_edge)?;
    Ok(dynamic.to_rgb8())
}

/// Render a page thumbnail to a GPUI `RenderImage` (BGRA).
pub fn render_thumbnail(
    pdf_path: &Path,
    page: &Page,
    max_edge: u32,
) -> Result<Arc<gpui::RenderImage>> {
    let dynamic = render_page_dynamic(pdf_path, page, max_edge)?;
    let mut rgba = dynamic.to_rgba8();
    for px in rgba.chunks_exact_mut(4) {
        px.swap(0, 2);
    }
    Ok(Arc::new(gpui::RenderImage::new(smallvec![Frame::new(rgba)])))
}

fn render_page_dynamic(
    pdf_path: &Path,
    page: &Page,
    max_edge: u32,
) -> Result<image::DynamicImage> {
    // Bind per call — Pdfium bindings are not Sync without extra features.
    let pdfium = Pdfium::new(bind_pdfium()?);
    let document = pdfium
        .load_pdf_from_file(pdf_path, None)
        .with_context(|| format!("PDFium open {}", pdf_path.display()))?;

    let index = page.page_index.saturating_sub(1) as u16;
    let pdf_page = document
        .pages()
        .get(index)
        .with_context(|| format!("PDFium page {}", page.page_index))?;

    let config = PdfRenderConfig::new()
        .set_target_width(max_edge as i32)
        .set_maximum_height(max_edge as i32);

    let bitmap = pdf_page
        .render_with_config(&config)
        .context("PDFium render")?;
    let mut dynamic = bitmap.as_image();

    if !page.crop.is_zero() {
        let w = dynamic.width();
        let h = dynamic.height();
        let x = (w as f32 * page.crop.left).round() as u32;
        let y = (h as f32 * page.crop.top).round() as u32;
        let cw = ((w as f32) * (1.0 - page.crop.left - page.crop.right))
            .round()
            .max(1.0) as u32;
        let ch = ((h as f32) * (1.0 - page.crop.top - page.crop.bottom))
            .round()
            .max(1.0) as u32;
        let cw = cw.min(w.saturating_sub(x)).max(1);
        let ch = ch.min(h.saturating_sub(y)).max(1);
        dynamic = dynamic.crop_imm(x, y, cw, ch);
    }

    let angle = page.angle.rem_euclid(360);
    Ok(match angle {
        90 => dynamic.rotate90(),
        180 => dynamic.rotate180(),
        270 => dynamic.rotate270(),
        _ => dynamic,
    })
}

/// Fallback solid placeholder when PDFium is unavailable.
pub fn placeholder_image(w: u32, h: u32) -> Arc<gpui::RenderImage> {
    let mut img = RgbaImage::new(w, h);
    for px in img.chunks_exact_mut(4) {
        px[0] = 0x44;
        px[1] = 0x44;
        px[2] = 0x55;
        px[3] = 0xff;
    }
    Arc::new(gpui::RenderImage::new(smallvec![Frame::new(img)]))
}
