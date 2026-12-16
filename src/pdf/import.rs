use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use lopdf::{Document, Object};
use tempfile::TempDir;
use uuid::Uuid;

use crate::model::{Dims, Page, SourceDoc, SourceRegistry};

/// Import one or more PDF paths into the registry and return new pages (in order).
pub fn import_pdfs(paths: &[PathBuf], registry: &mut SourceRegistry) -> Result<Vec<Page>> {
    let mut all = Vec::new();
    for path in paths {
        let pages = import_pdf(path, registry)?;
        all.extend(pages);
    }
    Ok(all)
}

pub fn import_pdf(path: &Path, registry: &mut SourceRegistry) -> Result<Vec<Page>> {
    if !path.exists() {
        bail!("File not found: {}", path.display());
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    if matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp") {
        return import_image(path, registry);
    }

    let temp = TempDir::new().context("create temp dir")?;
    let file_name = path
        .file_name()
        .map(|s| s.to_os_string())
        .unwrap_or_else(|| "document.pdf".into());
    let copy_path = temp.path().join(&file_name);
    fs::copy(path, &copy_path).with_context(|| format!("copy {}", path.display()))?;

    let doc = Document::load(&copy_path).with_context(|| format!("load {}", copy_path.display()))?;
    let pages_map = doc.get_pages();
    let mut page_indices: Vec<u32> = pages_map.keys().copied().collect();
    page_indices.sort_unstable();

    let mut page_sizes = Vec::with_capacity(page_indices.len());
    for &n in &page_indices {
        let size = page_media_size(&doc, n).unwrap_or(Dims::new(612.0, 792.0));
        page_sizes.push(size);
    }

    let description = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("document.pdf")
        .to_string();

    let source_id = Uuid::new_v4();
    let source = SourceDoc {
        id: source_id,
        original_path: path.to_path_buf(),
        copy_path: copy_path.clone(),
        page_count: page_indices.len() as u32,
        page_sizes: page_sizes.clone(),
        description: description.clone(),
    };
    registry.insert(source, Some(temp));

    let pages = page_indices
        .iter()
        .enumerate()
        .map(|(i, &n)| {
            let size = page_sizes
                .get(i)
                .copied()
                .unwrap_or(Dims::new(612.0, 792.0));
            Page::new(source_id, n, size, format!("{description} p{n}"))
        })
        .collect();

    Ok(pages)
}

/// Create a blank single-page PDF source and return `count` blank pages.
pub fn create_blank_pages(
    registry: &mut SourceRegistry,
    count: usize,
    size: Dims,
) -> Result<Vec<Page>> {
    if count == 0 {
        return Ok(Vec::new());
    }
    let temp = TempDir::new()?;
    let copy_path = temp.path().join("blank.pdf");
    write_blank_pdf(&copy_path, size)?;

    let source_id = Uuid::new_v4();
    let source = SourceDoc {
        id: source_id,
        original_path: PathBuf::from("blank.pdf"),
        copy_path: copy_path.clone(),
        page_count: 1,
        page_sizes: vec![size],
        description: "Blank".into(),
    };
    registry.insert(source, Some(temp));

    Ok((0..count)
        .map(|_| Page::new(source_id, 1, size, "Blank"))
        .collect())
}

fn write_blank_pdf(path: &Path, size: Dims) -> Result<()> {
    use lopdf::{dictionary, ObjectId};

    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let content_id = doc.add_object(lopdf::Stream::new(dictionary! {}, Vec::new()));
    let page_id = doc.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => pages_id,
        "MediaBox" => vec![0.into(), 0.into(), size.width.into(), size.height.into()],
        "Contents" => content_id,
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
    // Silence unused warning if ObjectId not otherwise used
    let _: ObjectId = pages_id;
    doc.save(path)?;
    Ok(())
}

fn import_image(path: &Path, registry: &mut SourceRegistry) -> Result<Vec<Page>> {
    let img = image::open(path).with_context(|| format!("open image {}", path.display()))?;
    let (w, h) = (img.width(), img.height());
    // Fit into roughly letter width at 72 dpi intuition: 1 px ≈ 1 pt for simplicity.
    let size = Dims::new(w as f32, h as f32);

    let temp = TempDir::new()?;
    let copy_path = temp.path().join("image.pdf");
    image_to_pdf(path, &copy_path, size)?;

    let description = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("image")
        .to_string();
    let source_id = Uuid::new_v4();
    let source = SourceDoc {
        id: source_id,
        original_path: path.to_path_buf(),
        copy_path,
        page_count: 1,
        page_sizes: vec![size],
        description: description.clone(),
    };
    registry.insert(source, Some(temp));
    Ok(vec![Page::new(source_id, 1, size, description)])
}

fn image_to_pdf(image_path: &Path, pdf_path: &Path, size: Dims) -> Result<()> {
    // Embed as a simple PDF with an XObject image using lopdf's raw objects is
    // involved; instead rasterize to a minimal PDF via JPEG/PNG stream.
    let img = image::open(image_path)?;
    let rgb = img.to_rgb8();
    let (w, h) = (rgb.width(), rgb.height());
    let mut jpeg_buf = Vec::new();
    {
        let mut cursor = std::io::Cursor::new(&mut jpeg_buf);
        let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut cursor, 90);
        encoder.encode(rgb.as_raw(), w, h, image::ExtendedColorType::Rgb8)?;
    }

    use lopdf::{dictionary, Stream};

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

    let contents = format!(
        "q\n{} 0 0 {} 0 0 cm\n/Im0 Do\nQ\n",
        size.width, size.height
    );
    let content_id = doc.add_object(Stream::new(dictionary! {}, contents.into_bytes()));

    let resources_id = doc.add_object(dictionary! {
        "XObject" => dictionary! {
            "Im0" => img_id,
        },
    });

    let page_id = doc.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => pages_id,
        "MediaBox" => vec![0.into(), 0.into(), size.width.into(), size.height.into()],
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
    doc.save(pdf_path)?;
    Ok(())
}

fn page_media_size(doc: &Document, page_num: u32) -> Result<Dims> {
    let pages = doc.get_pages();
    let page_id = *pages
        .get(&page_num)
        .with_context(|| format!("missing page {page_num}"))?;
    let page_dict = doc
        .get_dictionary(page_id)
        .map_err(|e| anyhow::anyhow!("{e}"))?;

    let box_obj = page_dict
        .get(b"MediaBox")
        .or_else(|_| page_dict.get(b"CropBox"))
        .map_err(|e| anyhow::anyhow!("{e}"))?;

    let arr = match box_obj {
        Object::Array(a) => a,
        Object::Reference(id) => match doc.get_object(*id).map_err(|e| anyhow::anyhow!("{e}"))? {
            Object::Array(a) => a,
            _ => bail!("MediaBox is not an array"),
        },
        _ => bail!("MediaBox is not an array"),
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
        bail!("invalid MediaBox");
    }
    Ok(Dims::new(nums[2] - nums[0], nums[3] - nums[1]))
}
