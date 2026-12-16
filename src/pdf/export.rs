use std::io::Cursor;
use std::path::Path;

use anyhow::{Context, Result, bail};
use image::codecs::jpeg::JpegEncoder;
use lopdf::{dictionary, Document, Object, Stream};

use crate::model::{Page, SourceRegistry};
use crate::pdf::render::render_page_rgb;

/// Raster export quality preset (WYSIWYG JPEG pages).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ExportPreset {
    /// Option 1 — high quality (current defaults).
    #[default]
    High,
    /// Option 2 — smaller file (lower resolution + JPEG quality).
    Compact,
}

impl ExportPreset {
    pub fn max_edge(self) -> u32 {
        match self {
            Self::High => 2400,
            Self::Compact => 1200,
        }
    }

    pub fn jpeg_quality(self) -> u8 {
        match self {
            Self::High => 88,
            Self::Compact => 65,
        }
    }

    pub fn dpi(self) -> f32 {
        match self {
            Self::High => 150.0,
            Self::Compact => 110.0,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::High => "Option 1 — High quality",
            Self::Compact => "Option 2 — Smaller file",
        }
    }
}

/// Export the workspace page list to a new PDF file using [`ExportPreset::High`].
pub fn export_pdf(pages: &[Page], sources: &SourceRegistry, path: &Path) -> Result<()> {
    export_pdf_with_preset(pages, sources, path, ExportPreset::High)
}

/// Export with an explicit quality preset.
///
/// Each workspace page is rasterized with the same pipeline as the grid
/// (PDFium + crop + `page.angle`) and embedded as a JPEG page so Save As
/// matches what the app shows — including source `/Rotate`.
pub fn export_pdf_with_preset(
    pages: &[Page],
    sources: &SourceRegistry,
    path: &Path,
    preset: ExportPreset,
) -> Result<()> {
    if pages.is_empty() {
        bail!("No pages to export");
    }

    let mut out = Document::with_version("1.5");
    let pages_id = out.new_object_id();
    let mut kid_ids: Vec<Object> = Vec::new();

    for page in pages {
        let src_path = sources
            .path_for(page.source_id)
            .with_context(|| format!("missing source {}", page.source_id))?;
        let rgb = render_page_rgb(src_path, page, preset.max_edge()).with_context(|| {
            format!("render page {} from {}", page.page_index, src_path.display())
        })?;
        let page_obj_id = embed_rgb_page(&mut out, pages_id, &rgb, preset)?;
        kid_ids.push(page_obj_id.into());
    }

    out.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => kid_ids,
            "Count" => pages.len() as i64,
        }),
    );

    let catalog_id = out.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    out.trailer.set("Root", catalog_id);
    out.save(path)
        .with_context(|| format!("save {}", path.display()))?;
    Ok(())
}

/// Export only selected pages (High quality).
pub fn export_selection(
    pages: &[Page],
    indices: &[usize],
    sources: &SourceRegistry,
    path: &Path,
) -> Result<()> {
    export_selection_with_preset(pages, indices, sources, path, ExportPreset::High)
}

pub fn export_selection_with_preset(
    pages: &[Page],
    indices: &[usize],
    sources: &SourceRegistry,
    path: &Path,
    preset: ExportPreset,
) -> Result<()> {
    let selected: Vec<Page> = indices
        .iter()
        .filter_map(|&i| pages.get(i).cloned())
        .collect();
    export_pdf_with_preset(&selected, sources, path, preset)
}

fn embed_rgb_page(
    doc: &mut Document,
    parent: lopdf::ObjectId,
    rgb: &image::RgbImage,
    preset: ExportPreset,
) -> Result<lopdf::ObjectId> {
    let (w, h) = (rgb.width(), rgb.height());
    let mut jpeg_buf = Vec::new();
    {
        let mut cursor = Cursor::new(&mut jpeg_buf);
        let mut encoder = JpegEncoder::new_with_quality(&mut cursor, preset.jpeg_quality());
        encoder.encode(rgb.as_raw(), w, h, image::ExtendedColorType::Rgb8)?;
    }

    let dpi = preset.dpi();
    let page_w = w as f32 * 72.0 / dpi;
    let page_h = h as f32 * 72.0 / dpi;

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

    Ok(doc.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => parent,
        "MediaBox" => vec![0.into(), 0.into(), page_w.into(), page_h.into()],
        "Contents" => content_id,
        "Resources" => resources_id,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Dims, SourceRegistry};
    use crate::pdf::import::{create_blank_pages, import_pdf};
    use crate::rules::{run_ex, RuleSet};
    use std::path::PathBuf;
    use tempfile::tempdir;

    #[test]
    fn export_blank_pages_roundtrip() {
        let mut registry = SourceRegistry::new();
        let pages = create_blank_pages(&mut registry, 3, Dims::new(200.0, 300.0)).unwrap();
        assert_eq!(pages.len(), 3);
        let dir = tempdir().unwrap();
        let out = dir.path().join("out.pdf");
        export_pdf(&pages, &registry, &out).unwrap();
        let doc = Document::load(&out).unwrap();
        assert_eq!(doc.get_pages().len(), 3);
    }

    #[test]
    fn export_unbound_flip_matches_visual_aspects() {
        let path = PathBuf::from(
            "/Users/phonenyo/Downloads/ဘကြီး စာအုပ်အကြီးများ 3/(၈)facebookဓနယောဂများ.pdf",
        );
        if !path.exists() {
            return;
        }
        let mut registry = SourceRegistry::new();
        let Ok(input) = import_pdf(&path, &mut registry) else {
            return;
        };
        let set = RuleSet::example_unbound_flip();
        let pages = run_ex(&input, &set.rules, set.reverse_deferred).unwrap();
        let dir = tempdir().unwrap();
        let out = dir.path().join("flip-out.pdf");
        export_pdf_with_preset(&pages, &registry, &out, ExportPreset::High).unwrap();

        let doc = Document::load(&out).unwrap();
        let exported = doc.get_pages();
        assert_eq!(exported.len(), pages.len());

        for n in 1..=exported.len().min(6) as u32 {
            let id = *exported.get(&n).unwrap();
            let d = doc.get_dictionary(id).unwrap();
            assert!(
                d.get(b"Rotate").is_err(),
                "exported page {n} should not set /Rotate"
            );
            let mb = media_box_size(&doc, id).unwrap();
            assert!(
                mb.1 > mb.0,
                "page {n} should be taller than wide (got {}x{})",
                mb.0,
                mb.1
            );
        }
    }

    #[test]
    fn export_compact_smaller_than_high() {
        let path = PathBuf::from(
            "/Users/phonenyo/Downloads/ဘကြီး စာအုပ်အကြီးများ 3/(၈)facebookဓနယောဂများ.pdf",
        );
        if !path.exists() {
            return;
        }
        let mut registry = SourceRegistry::new();
        let Ok(input) = import_pdf(&path, &mut registry) else {
            return;
        };
        let set = RuleSet::example_unbound_flip();
        let pages = run_ex(&input, &set.rules, set.reverse_deferred).unwrap();
        // Use a short prefix so the test stays fast.
        let sample: Vec<Page> = pages.into_iter().take(8).collect();

        let dir = tempdir().unwrap();
        let high_path = dir.path().join("high.pdf");
        let compact_path = dir.path().join("compact.pdf");
        export_pdf_with_preset(&sample, &registry, &high_path, ExportPreset::High).unwrap();
        export_pdf_with_preset(&sample, &registry, &compact_path, ExportPreset::Compact).unwrap();

        let high_doc = Document::load(&high_path).unwrap();
        let compact_doc = Document::load(&compact_path).unwrap();
        assert_eq!(high_doc.get_pages().len(), sample.len());
        assert_eq!(compact_doc.get_pages().len(), sample.len());

        for n in 1..=compact_doc.get_pages().len().min(4) as u32 {
            let id = *compact_doc.get_pages().get(&n).unwrap();
            let mb = media_box_size(&compact_doc, id).unwrap();
            assert!(mb.1 > mb.0, "compact page {n} should be portrait-ish");
        }

        let high_len = std::fs::metadata(&high_path).unwrap().len();
        let compact_len = std::fs::metadata(&compact_path).unwrap().len();
        assert!(
            compact_len < high_len,
            "Compact ({compact_len}) should be smaller than High ({high_len})"
        );
    }

    fn media_box_size(doc: &Document, page_id: lopdf::ObjectId) -> Result<(f32, f32)> {
        let dict = doc
            .get_dictionary(page_id)
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        let box_obj = dict
            .get(b"MediaBox")
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        let arr = match box_obj {
            Object::Array(a) => a.clone(),
            _ => bail!("bad MediaBox"),
        };
        let nums: Vec<f32> = arr
            .iter()
            .filter_map(|o| match o {
                Object::Integer(i) => Some(*i as f32),
                Object::Real(r) => Some(*r),
                _ => None,
            })
            .collect();
        if nums.len() < 4 {
            bail!("MediaBox too short");
        }
        Ok((nums[2] - nums[0], nums[3] - nums[1]))
    }
}
