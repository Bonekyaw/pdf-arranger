//! Merge multiple workspace pages onto one sheet.

use std::io::Cursor;
use std::path::Path;

use anyhow::{Context, Result, bail};
use image::codecs::jpeg::JpegEncoder;
use image::{Rgb, RgbImage, imageops};
use lopdf::{dictionary, Document, Object, Stream};
use tempfile::TempDir;
use uuid::Uuid;

use crate::model::{Dims, Page, SourceDoc, SourceRegistry};
use crate::pdf::render::render_page_rgb;
use crate::pdf::split::MergeLayout;

const MERGE_MAX_EDGE: u32 = 2000;
const MERGE_JPEG_QUALITY: u8 = 88;
const MERGE_DPI: f32 = 150.0;
/// Outer / stacked spacing (~0.08").
const MERGE_MARGIN_PX: u32 = 12;
/// Center fold gutter for side-by-side (~0.7" / 18mm) so a printed sheet
/// can be folded down the middle into a booklet without eating content.
const MERGE_FOLD_GUTTER_PX: u32 = 105;

/// Merge the given pages into a single sheet PDF page and register it as a source.
pub fn merge_pages_to_sheet(
    pages: &[Page],
    layout: &MergeLayout,
    registry: &mut SourceRegistry,
) -> Result<Page> {
    if pages.len() < 2 {
        bail!("Select at least 2 pages to merge");
    }

    let mut images = Vec::with_capacity(pages.len());
    for page in pages {
        let src_path = registry
            .path_for(page.source_id)
            .with_context(|| format!("missing source {}", page.source_id))?;
        let rgb = render_page_rgb(src_path, page, MERGE_MAX_EDGE)
            .with_context(|| format!("render page {} for merge", page.page_index))?;
        images.push(rgb);
    }

    let side_by_side = layout.columns >= layout.rows && layout.columns > 1;
    let sheet = if side_by_side {
        compose_side_by_side(&images)
    } else {
        compose_stacked(&images)
    };

    let temp = TempDir::new()?;
    let sheet_path = temp.path().join("merged.pdf");
    write_rgb_pdf(&sheet, &sheet_path)?;

    let keep = TempDir::new()?;
    let kept = keep.path().join("merged.pdf");
    std::fs::copy(&sheet_path, &kept)?;

    let page_w = sheet.width() as f32 * 72.0 / MERGE_DPI;
    let page_h = sheet.height() as f32 * 72.0 / MERGE_DPI;
    let sheet_size = Dims::new(page_w, page_h);

    let source_id = Uuid::new_v4();
    let source = SourceDoc {
        id: source_id,
        original_path: Path::new("merged.pdf").to_path_buf(),
        copy_path: kept,
        page_count: 1,
        page_sizes: vec![sheet_size],
        description: "Merged".into(),
    };
    registry.insert(source, Some(keep));
    Ok(Page::new(source_id, 1, sheet_size, "Merged"))
}

fn compose_side_by_side(images: &[RgbImage]) -> RgbImage {
    let target_h = images.iter().map(|i| i.height()).max().unwrap_or(1).max(1);
    let scaled: Vec<RgbImage> = images
        .iter()
        .map(|img| scale_to_height(img, target_h))
        .collect();
    let n = scaled.len() as u32;
    let gaps = n.saturating_sub(1);
    let content_w: u32 = scaled.iter().map(|i| i.width()).sum();
    // Outer margins stay small; gaps between pages use the fold gutter.
    let w = content_w + MERGE_MARGIN_PX * 2 + MERGE_FOLD_GUTTER_PX * gaps;
    let h = target_h + MERGE_MARGIN_PX * 2;
    let mut out = RgbImage::from_pixel(w, h, Rgb([255, 255, 255]));
    let mut x = MERGE_MARGIN_PX;
    for (i, img) in scaled.iter().enumerate() {
        let y = MERGE_MARGIN_PX + (target_h.saturating_sub(img.height())) / 2;
        paste(&mut out, img, x, y);
        x += img.width();
        if (i as u32) + 1 < n {
            x += MERGE_FOLD_GUTTER_PX;
        }
    }
    out
}

fn compose_stacked(images: &[RgbImage]) -> RgbImage {
    let target_w = images.iter().map(|i| i.width()).max().unwrap_or(1).max(1);
    let scaled: Vec<RgbImage> = images
        .iter()
        .map(|img| scale_to_width(img, target_w))
        .collect();
    let n = scaled.len() as u32;
    let content_h: u32 = scaled.iter().map(|i| i.height()).sum();
    let w = target_w + MERGE_MARGIN_PX * 2;
    let h = content_h + MERGE_MARGIN_PX * (n + 1);
    let mut out = RgbImage::from_pixel(w, h, Rgb([255, 255, 255]));
    let mut y = MERGE_MARGIN_PX;
    for img in &scaled {
        let x = MERGE_MARGIN_PX + (target_w.saturating_sub(img.width())) / 2;
        paste(&mut out, img, x, y);
        y += img.height() + MERGE_MARGIN_PX;
    }
    out
}

fn scale_to_height(img: &RgbImage, target_h: u32) -> RgbImage {
    if img.height() == 0 || img.height() == target_h {
        return img.clone();
    }
    let target_w = ((img.width() as f32) * (target_h as f32) / (img.height() as f32))
        .round()
        .max(1.0) as u32;
    imageops::resize(img, target_w, target_h, imageops::FilterType::Lanczos3)
}

fn scale_to_width(img: &RgbImage, target_w: u32) -> RgbImage {
    if img.width() == 0 || img.width() == target_w {
        return img.clone();
    }
    let target_h = ((img.height() as f32) * (target_w as f32) / (img.width() as f32))
        .round()
        .max(1.0) as u32;
    imageops::resize(img, target_w, target_h, imageops::FilterType::Lanczos3)
}

fn paste(dst: &mut RgbImage, src: &RgbImage, x0: u32, y0: u32) {
    for (x, y, px) in src.enumerate_pixels() {
        let dx = x0 + x;
        let dy = y0 + y;
        if dx < dst.width() && dy < dst.height() {
            dst.put_pixel(dx, dy, *px);
        }
    }
}

fn write_rgb_pdf(rgb: &RgbImage, path: &Path) -> Result<()> {
    let (w, h) = (rgb.width(), rgb.height());
    let mut jpeg_buf = Vec::new();
    {
        let mut cursor = Cursor::new(&mut jpeg_buf);
        let mut encoder = JpegEncoder::new_with_quality(&mut cursor, MERGE_JPEG_QUALITY);
        encoder.encode(rgb.as_raw(), w, h, image::ExtendedColorType::Rgb8)?;
    }

    let page_w = w as f32 * 72.0 / MERGE_DPI;
    let page_h = h as f32 * 72.0 / MERGE_DPI;

    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();

    let img_id = doc.add_object(Stream::new(
        dictionary! {
            "Type" => "XObject",
            "Subtype" => "Image",
            "Width" => w as i64,
            "Height" => h as i64,
            "ColorSpace" => "DeviceRGB",
            "BitsPerComponent" => 8,
            "Filter" => "DCTDecode",
            "Length" => jpeg_buf.len() as i64,
        },
        jpeg_buf,
    ));

    let contents = format!("q\n{page_w} 0 0 {page_h} 0 0 cm\n/Im0 Do\nQ\n");
    let content_id = doc.add_object(Stream::new(dictionary! {}, contents.into_bytes()));
    let resources_id = doc.add_object(dictionary! {
        "XObject" => dictionary! {
            "Im0" => img_id,
        },
    });
    let page_id = doc.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => pages_id,
        "MediaBox" => vec![0.into(), 0.into(), page_w.into(), page_h.into()],
        "Contents" => content_id,
        "Resources" => resources_id,
    });
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => vec![page_id.into()],
            "Count" => 1,
        }),
    );
    let catalog_id = doc.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    doc.trailer.set("Root", catalog_id);
    doc.save(path)
        .with_context(|| format!("save merged {}", path.display()))?;
    Ok(())
}
