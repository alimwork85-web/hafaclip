use crate::image_meta::read_jpeg_file_orientation;
use flate2::write::ZlibEncoder;
use flate2::Compression;
use image::{DynamicImage, GenericImageView, ImageFormat};
use std::fs;
use std::io::Write;
use std::path::PathBuf;

fn apply_orientation(img: DynamicImage, orientation: u16) -> DynamicImage {
    match orientation {
        2 => img.fliph(),
        3 => img.rotate180(),
        4 => img.flipv(),
        5 => img.rotate90().fliph(),
        6 => img.rotate90(),
        7 => img.rotate270().fliph(),
        8 => img.rotate270(),
        _ => img,
    }
}

/// Composites RGBA onto white and returns raw RGB24 bytes plus `(width, height)`.
fn image_to_rgb24(bytes: &[u8]) -> Result<(u32, u32, Vec<u8>), String> {
    let format = image::guess_format(bytes).map_err(|e| format!("Unsupported image: {e}"))?;
    let mut img = image::load_from_memory(bytes).map_err(|e| format!("Decode failed: {e}"))?;
    if format == ImageFormat::Jpeg {
        let orientation = read_jpeg_file_orientation(bytes);
        if orientation != 1 {
            img = apply_orientation(img, orientation);
        }
    }
    let (w, h) = img.dimensions();
    let rgba = img.to_rgba8();
    let mut rgb = Vec::with_capacity((w as usize) * (h as usize) * 3);
    for px in rgba.pixels() {
        let [r, g, b, a] = px.0;
        if a == 255 {
            rgb.extend_from_slice(&[r, g, b]);
        } else {
            let alpha = a as u16;
            let inv = 255 - alpha;
            rgb.push(((r as u16 * alpha + 255 * inv) / 255) as u8);
            rgb.push(((g as u16 * alpha + 255 * inv) / 255) as u8);
            rgb.push(((b as u16 * alpha + 255 * inv) / 255) as u8);
        }
    }
    Ok((w, h, rgb))
}

/// Generates a multi-page A4 PDF with one centered, scaled-to-fit image per page.
pub fn build_images_pdf(files: &[PathBuf]) -> Result<Vec<u8>, String> {
    if files.is_empty() {
        return Err("These files no longer exist".into());
    }

    const PAGE_W: f64 = 595.28;
    const PAGE_H: f64 = 841.89;

    struct PageData {
        img_w: u32,
        img_h: u32,
        compressed_rgb: Vec<u8>,
        draw_w: f64,
        draw_h: f64,
        dx: f64,
        dy: f64,
    }

    let mut pages = Vec::with_capacity(files.len());
    for path in files {
        let bytes = fs::read(path).map_err(|_| "These files no longer exist".to_string())?;
        let (img_w, img_h, rgb) = image_to_rgb24(&bytes)?;
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
        encoder
            .write_all(&rgb)
            .map_err(|e| format!("PDF compression failed: {e}"))?;
        let compressed_rgb = encoder
            .finish()
            .map_err(|e| format!("PDF compression failed: {e}"))?;

        let scale = (PAGE_W / img_w.max(1) as f64).min(PAGE_H / img_h.max(1) as f64);
        let draw_w = img_w as f64 * scale;
        let draw_h = img_h as f64 * scale;
        let dx = (PAGE_W - draw_w) / 2.0;
        let dy = (PAGE_H - draw_h) / 2.0;
        pages.push(PageData {
            img_w,
            img_h,
            compressed_rgb,
            draw_w,
            draw_h,
            dx,
            dy,
        });
    }

    let mut pdf = Vec::new();
    pdf.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");

    let mut offsets: Vec<usize> = vec![0]; // obj 0 is free

    let page_count = pages.len();
    // Object layout:
    // 1: Catalog
    // 2: Pages
    // For page i (0..page_count):
    //   page_obj = 3 + i * 3
    //   content_obj = 3 + i * 3 + 1
    //   image_obj = 3 + i * 3 + 2
    let kids: Vec<String> = (0..page_count).map(|i| format!("{} 0 R", 3 + i * 3)).collect();

    let push_obj = |buf: &mut Vec<u8>, offsets: &mut Vec<usize>, id: usize, body: &[u8]| {
        offsets.push(buf.len());
        buf.extend_from_slice(format!("{id} 0 obj\n").as_bytes());
        buf.extend_from_slice(body);
        buf.extend_from_slice(b"\nendobj\n");
    };

    push_obj(&mut pdf, &mut offsets, 1, b"<< /Type /Catalog /Pages 2 0 R >>");
    push_obj(
        &mut pdf,
        &mut offsets,
        2,
        format!("<< /Type /Pages /Kids [{}] /Count {} >>", kids.join(" "), page_count).as_bytes(),
    );

    for (i, p) in pages.iter().enumerate() {
        let page_id = 3 + i * 3;
        let content_id = page_id + 1;
        let image_id = page_id + 2;

        let page_dict = format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {PAGE_W:.2} {PAGE_H:.2}] /Resources << /XObject << /Im0 {image_id} 0 R >> >> /Contents {content_id} 0 R >>"
        );
        push_obj(&mut pdf, &mut offsets, page_id, page_dict.as_bytes());

        let cmd = format!(
            "q\n{:.2} 0 0 {:.2} {:.2} {:.2} cm\n/Im0 Do\nQ\n",
            p.draw_w, p.draw_h, p.dx, p.dy
        );
        let content_obj = format!(
            "<< /Length {} >>\nstream\n{cmd}endstream",
            cmd.len()
        );
        push_obj(&mut pdf, &mut offsets, content_id, content_obj.as_bytes());

        offsets.push(pdf.len());
        pdf.extend_from_slice(
            format!(
                "{image_id} 0 obj\n<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /FlateDecode /Length {} >>\nstream\n",
                p.img_w,
                p.img_h,
                p.compressed_rgb.len()
            )
            .as_bytes(),
        );
        pdf.extend_from_slice(&p.compressed_rgb);
        pdf.extend_from_slice(b"\nendstream\nendobj\n");
    }

    let xref_pos = pdf.len();
    pdf.extend_from_slice(format!("xref\n0 {}\n", offsets.len()).as_bytes());
    pdf.extend_from_slice(b"0000000000 65535 f \n");
    for off in &offsets[1..] {
        pdf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    pdf.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_pos}\n%%EOF\n",
            offsets.len()
        )
        .as_bytes(),
    );

    Ok(pdf)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, Rgba};
    use std::io::Cursor;

    #[test]
    fn builds_valid_multipage_a4_pdf() {
        let dir = std::env::temp_dir().join(format!("hafaclip-pdf-test-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let mut paths = Vec::new();
        for i in 0..2 {
            let img: ImageBuffer<Rgba<u8>, Vec<u8>> =
                ImageBuffer::from_pixel(40, 20, Rgba([200, 100, 50, 128]));
            let mut png = Vec::new();
            DynamicImage::ImageRgba8(img)
                .write_to(&mut Cursor::new(&mut png), ImageFormat::Png)
                .unwrap();
            let p = dir.join(format!("p{i}.png"));
            fs::write(&p, png).unwrap();
            paths.push(p);
        }

        let pdf = build_images_pdf(&paths).unwrap();
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.starts_with("%PDF-1.4"));
        assert!(text.contains("/Count 2"));
        assert!(text.contains("/Type /Page"));
        assert!(text.contains("xref"));
        assert!(text.ends_with("%%EOF\n"));

        let _ = fs::remove_dir_all(&dir);
    }
}
