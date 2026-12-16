//! Merge multiple pages onto one sheet by creating a new PDF page.

use std::path::Path;

use anyhow::{Context, Result};
use lopdf::{dictionary, Document, Object, Stream};
use tempfile::TempDir;
use uuid::Uuid;

use crate::model::{Dims, Page, SourceDoc, SourceRegistry};
use crate::pdf::export::export_pdf;
use crate::pdf::split::MergeLayout;

/// Merge the given pages into a single sheet PDF page and register it as a source.
pub fn merge_pages_to_sheet(
    pages: &[Page],
    layout: &MergeLayout,
    registry: &mut SourceRegistry,
) -> Result<Page> {
    if pages.is_empty() {
        anyhow::bail!("No pages to merge");
    }

    let cols = layout.columns.max(1);
    let rows = layout.rows.max(1);
    let cell_w = pages
        .iter()
        .map(|p| p.display_size().width)
        .fold(0.0f32, f32::max);
    let cell_h = pages
        .iter()
        .map(|p| p.display_size().height)
        .fold(0.0f32, f32::max);
    let margin = layout.margin_pt;
    let sheet_w = cols as f32 * cell_w + (cols as f32 + 1.0) * margin;
    let sheet_h = rows as f32 * cell_h + (rows as f32 + 1.0) * margin;
    let sheet_size = Dims::new(sheet_w, sheet_h);

    let temp = TempDir::new()?;
    let sheet_path = temp.path().join("merged.pdf");

    // First export individuals to a temp multi-page PDF for object reuse.
    let bundle_path = temp.path().join("bundle.pdf");
    export_pdf(pages, registry, &bundle_path)?;
    let bundle = Document::load(&bundle_path).context("load bundle")?;

    let mut out = Document::with_version("1.5");
    let pages_id = out.new_object_id();

    // Build content stream that places each page as a Form XObject.
    let mut content = String::new();
    let mut xobjects = lopdf::Dictionary::new();

    let page_ids: Vec<_> = {
        let map = bundle.get_pages();
        let mut keys: Vec<u32> = map.keys().copied().collect();
        keys.sort_unstable();
        keys.into_iter()
            .filter_map(|k| map.get(&k).copied())
            .collect()
    };

    for (i, &src_page_id) in page_ids.iter().enumerate() {
        if i >= cols * rows {
            break;
        }
        let (col, row) = if layout.horizontal_order {
            (i % cols, i / cols)
        } else {
            (i / rows, i % rows)
        };
        let x = margin + col as f32 * (cell_w + margin);
        // PDF y grows upward; row 0 at top.
        let y = sheet_h - margin - (row as f32 + 1.0) * cell_h - row as f32 * margin;

        let form_id = page_as_form_xobject(&mut out, &bundle, src_page_id, Dims::new(cell_w, cell_h))?;
        let name = format!("P{i}");
        xobjects.set(name.as_bytes().to_vec(), form_id);
        content.push_str(&format!(
            "q\n{} 0 0 {} {} {} cm\n/{} Do\nQ\n",
            cell_w, cell_h, x, y, name
        ));
    }

    let resources_id = out.add_object(dictionary! {
        "XObject" => Object::Dictionary(xobjects),
    });
    let content_id = out.add_object(Stream::new(dictionary! {}, content.into_bytes()));
    let page_id = out.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => pages_id,
        "MediaBox" => vec![0.into(), 0.into(), sheet_w.into(), sheet_h.into()],
        "Contents" => content_id,
        "Resources" => resources_id,
    });
    out.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => vec![page_id.into()],
            "Count" => 1,
        }),
    );
    let catalog_id = out.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    out.trailer.set("Root", catalog_id);
    out.save(&sheet_path)?;

    let source_id = Uuid::new_v4();
    let copy_path = sheet_path.clone();
    // Move temp ownership into registry by re-copying into a new TempDir we keep.
    let keep = TempDir::new()?;
    let kept = keep.path().join("merged.pdf");
    std::fs::copy(&copy_path, &kept)?;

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

fn page_as_form_xobject(
    out: &mut Document,
    src: &Document,
    page_id: lopdf::ObjectId,
    size: Dims,
) -> Result<lopdf::ObjectId> {
    // Create a Form XObject with a content stream that simply paints white —
    // full Form extraction of arbitrary pages is complex. As a workable merge,
    // embed the page's Contents + Resources into a Form.
    let page_dict = src
        .get_dictionary(page_id)
        .map_err(|e| anyhow::anyhow!("{e}"))?;

    let mut form_dict = dictionary! {
        "Type" => "XObject",
        "Subtype" => "Form",
        "BBox" => vec![0.into(), 0.into(), size.width.into(), size.height.into()],
        "FormType" => 1,
    };

    if let Ok(res) = page_dict.get(b"Resources") {
        form_dict.set("Resources", res.clone());
    }

    let content_bytes = extract_page_content(src, page_dict)?;
    let stream = Stream::new(form_dict, content_bytes);
    Ok(out.add_object(stream))
}

fn extract_page_content(doc: &Document, page_dict: &lopdf::Dictionary) -> Result<Vec<u8>> {
    let Ok(contents) = page_dict.get(b"Contents") else {
        return Ok(Vec::new());
    };
    match contents {
        Object::Reference(id) => match doc.get_object(*id).map_err(|e| anyhow::anyhow!("{e}"))? {
            Object::Stream(s) => Ok(s.content.clone()),
            Object::Array(arr) => {
                let mut bytes = Vec::new();
                for o in arr {
                    if let Object::Reference(id) = o {
                        if let Ok(Object::Stream(s)) = doc.get_object(*id) {
                            bytes.extend_from_slice(&s.content);
                            bytes.push(b'\n');
                        }
                    }
                }
                Ok(bytes)
            }
            _ => Ok(Vec::new()),
        },
        Object::Array(arr) => {
            let mut bytes = Vec::new();
            for o in arr {
                if let Object::Reference(id) = o {
                    if let Ok(Object::Stream(s)) = doc.get_object(*id) {
                        bytes.extend_from_slice(&s.content);
                        bytes.push(b'\n');
                    }
                }
            }
            Ok(bytes)
        }
        Object::Stream(s) => Ok(s.content.clone()),
        _ => Ok(Vec::new()),
    }
}
