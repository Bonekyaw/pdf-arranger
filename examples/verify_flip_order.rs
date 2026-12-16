//! Compare Unbound Flip Emit #1 vs #2 by saving early result page PNGs.
//! cargo run --example verify_flip_order

use std::path::PathBuf;

use image::ImageFormat;
use pdfium_render::prelude::*;

fn bind_pdfium() -> Result<Box<dyn PdfiumLibraryBindings>, String> {
    let vendor = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("vendor/pdfium/libpdfium.dylib");
    Pdfium::bind_to_library(&vendor).map_err(|e| format!("{e}"))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // This example only renders; engine comparison is in unit tests.
    // For visual check we shell out via `cargo test` env — keep this as PDF page dump helper.
    let pdf = std::env::args()
        .nth(1)
        .unwrap_or_else(|| {
            "/Users/phonenyo/Downloads/ဘကြီး စာအုပ်အကြီးများ 3/(၈)facebookဓနယောဂများ.pdf"
                .into()
        });
    let out_dir = PathBuf::from("/tmp/pdf-ranger-flip-dump");
    std::fs::create_dir_all(&out_dir)?;

    let pdfium = Pdfium::new(bind_pdfium()?);
    let doc = pdfium.load_pdf_from_file(&pdf, None)?;
    // Render spreads 5–8 full for reference
    for i in [4u16, 5, 6, 7] {
        let page = doc.pages().get(i)?;
        let w = page.width().value;
        let h = page.height().value;
        let scale = 900.0 / w.max(h);
        let image = page
            .render_with_config(
                &PdfRenderConfig::new()
                    .set_target_width((w * scale) as i32)
                    .set_maximum_height((h * scale) as i32),
            )?
            .as_image()
            .into_rgb8();
        let path = out_dir.join(format!("spread-{:02}.png", i + 1));
        image.save_with_format(&path, ImageFormat::Png)?;
        println!("wrote {}", path.display());
    }
    Ok(())
}
