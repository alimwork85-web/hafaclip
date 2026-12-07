//! Removes camera/location/date/comment metadata from JPEG and PNG bytes without re-encoding.

const JPEG_DROP: &[u8] = &[0xe1, 0xec, 0xed, 0xfe];
const PNG_DROP: &[&[u8; 4]] = &[b"tEXt", b"zTXt", b"iTXt", b"eXIf", b"tIME"];

/// EXIF orientation (1-8) of a JPEG APP1 segment body, read so clean copies keep orientation.
pub fn jpeg_orientation(app1: &[u8]) -> u16 {
    if app1.get(0..6) != Some(b"Exif\0\0") {
        return 1;
    }
    let tiff = &app1[6..];
    if tiff.len() < 8 {
        return 1;
    }
    let le = tiff.get(0..2) == Some(b"II");
    let u16_at = |o: usize| -> Option<u16> {
        let b: [u8; 2] = tiff.get(o..o + 2)?.try_into().ok()?;
        Some(if le { u16::from_le_bytes(b) } else { u16::from_be_bytes(b) })
    };
    let u32_at = |o: usize| -> Option<u32> {
        let b: [u8; 4] = tiff.get(o..o + 4)?.try_into().ok()?;
        Some(if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) })
    };

    let Some(ifd) = u32_at(4).map(|v| v as usize) else { return 1 };
    let Some(count) = u16_at(ifd) else { return 1 };
    for i in 0..count as usize {
        let e = ifd + 2 + i * 12;
        if u16_at(e) == Some(0x0112) {
            return u16_at(e + 8).unwrap_or(1);
        }
    }
    1
}

/// Reads EXIF orientation directly from a full JPEG buffer.
pub fn read_jpeg_file_orientation(buf: &[u8]) -> u16 {
    if buf.len() <= 3 || buf[0] != 0xff || buf[1] != 0xd8 {
        return 1;
    }
    let mut i = 2usize;
    while i + 4 <= buf.len() && buf[i] == 0xff {
        let marker = buf[i + 1];
        if marker == 0xda {
            break;
        }
        let len = u16::from_be_bytes([buf[i + 2], buf[i + 3]]) as usize;
        if len < 2 || i + 2 + len > buf.len() {
            break;
        }
        if marker == 0xe1 {
            return jpeg_orientation(&buf[i + 4..i + 2 + len]);
        }
        i += 2 + len;
    }
    1
}

fn orientation_segment(o: u16) -> Vec<u8> {
    let mut seg = Vec::with_capacity(30);
    seg.extend_from_slice(&[0xff, 0xe1, 0x00, 28]);
    seg.extend_from_slice(b"Exif\0\0MM\0*");
    seg.extend_from_slice(&[0, 0, 0, 8, 0, 1, 0x01, 0x12, 0, 3, 0, 0, 0, 1, 0, o as u8, 0, 0, 0, 0, 0, 0]);
    seg
}

fn strip_jpeg(buf: &[u8]) -> Vec<u8> {
    let mut parts: Vec<&[u8]> = vec![&buf[0..2]];
    let mut orientation = 1u16;
    let mut i = 2usize;
    while i + 4 <= buf.len() && buf[i] == 0xff {
        let marker = buf[i + 1];
        if marker == 0xda {
            break;
        }
        let len = u16::from_be_bytes([buf[i + 2], buf[i + 3]]) as usize;
        let Some(end) = i.checked_add(2 + len) else { break };
        if end > buf.len() {
            break;
        }
        let seg = &buf[i..end];
        if marker == 0xe1 && orientation == 1 && len >= 2 {
            orientation = jpeg_orientation(&seg[4..]);
        }
        if !JPEG_DROP.contains(&marker) {
            parts.push(seg);
        }
        i = end;
    }
    let mut out = Vec::with_capacity(buf.len());
    out.extend_from_slice(parts[0]);
    if (2..=8).contains(&orientation) {
        out.extend_from_slice(&orientation_segment(orientation));
    }
    for p in &parts[1..] {
        out.extend_from_slice(p);
    }
    out.extend_from_slice(&buf[i..]);
    out
}

fn strip_png(buf: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(buf.len());
    out.extend_from_slice(&buf[0..8]);
    let mut i = 8usize;
    while i + 12 <= buf.len() {
        let len = u32::from_be_bytes([buf[i], buf[i + 1], buf[i + 2], buf[i + 3]]) as usize;
        let Some(end) = i.checked_add(12).and_then(|v| v.checked_add(len)) else { break };
        if end > buf.len() {
            break;
        }
        let chunk_type = &buf[i + 4..i + 8];
        if !PNG_DROP.iter().any(|d| d.as_slice() == chunk_type) {
            out.extend_from_slice(&buf[i..end]);
        }
        i = end;
    }
    out
}

/// Returns cleaned JPEG/PNG bytes, or `None` for other formats.
pub fn strip_metadata(buf: &[u8]) -> Option<Vec<u8>> {
    if buf.len() > 3 && buf[0] == 0xff && buf[1] == 0xd8 {
        return Some(strip_jpeg(buf));
    }
    if buf.len() > 8 && &buf[1..4] == b"PNG" {
        return Some(strip_png(buf));
    }
    None
}

pub fn is_cleanable(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.ends_with(".jpg") || lower.ends_with(".jpeg") || lower.ends_with(".png")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seg(marker: u8, body: &[u8]) -> Vec<u8> {
        let mut out = vec![0xff, marker];
        out.extend_from_slice(&((body.len() + 2) as u16).to_be_bytes());
        out.extend_from_slice(body);
        out
    }

    #[test]
    fn jpeg_drops_exif_xmp_iptc_comments_keeps_icc_and_orientation() {
        let exif = b"Exif\0\0MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\0\0\0\0GPS-SECRET";
        let mut jpg = vec![0xff, 0xd8];
        jpg.extend_from_slice(&seg(0xe0, b"JFIF\0"));
        jpg.extend_from_slice(&seg(0xe1, exif));
        jpg.extend_from_slice(&seg(0xe2, b"ICC_PROFILE\0"));
        jpg.extend_from_slice(&seg(0xed, b"Photoshop IPTC"));
        jpg.extend_from_slice(&seg(0xfe, b"a comment"));
        jpg.extend_from_slice(&[0xff, 0xda, 0, 2, 1, 2, 3, 0xff, 0xd9]);

        let out = strip_metadata(&jpg).unwrap();
        let text = String::from_utf8_lossy(&out);
        for gone in ["GPS-SECRET", "Photoshop", "a comment"] {
            assert!(!text.contains(gone), "{gone} remained");
        }
        assert!(text.contains("ICC_PROFILE") && text.contains("JFIF"));
        assert!(out.ends_with(&[0xff, 0xda, 0, 2, 1, 2, 3, 0xff, 0xd9]));
        assert!(out.windows(10).any(|w| w == [0x01, 0x12, 0, 3, 0, 0, 0, 1, 0, 6]));
    }

    #[test]
    fn png_drops_text_exif_time_keeps_rest() {
        fn chunk(ty: &[u8; 4], data: &[u8]) -> Vec<u8> {
            let mut v = (data.len() as u32).to_be_bytes().to_vec();
            v.extend_from_slice(ty);
            v.extend_from_slice(data);
            v.extend_from_slice(&[0, 0, 0, 0]);
            v
        }
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        png.extend_from_slice(&chunk(b"IHDR", &[0; 13]));
        png.extend_from_slice(&chunk(b"iCCP", b"sRGB\0\0"));
        png.extend_from_slice(&chunk(b"tEXt", b"Author\0me"));
        png.extend_from_slice(&chunk(b"eXIf", b"GPS-SECRET"));
        png.extend_from_slice(&chunk(b"IDAT", &[1, 2, 3, 4]));
        png.extend_from_slice(&chunk(b"IEND", b""));

        let out = strip_metadata(&png).unwrap();
        let text = String::from_utf8_lossy(&out);
        assert!(!text.contains("GPS-SECRET") && !text.contains("Author"));
        for kept in ["IHDR", "iCCP", "IDAT", "IEND"] {
            assert!(text.contains(kept), "{kept} missing");
        }
    }

    #[test]
    fn other_bytes_untouched() {
        assert_eq!(strip_metadata(b"GIF89a"), None);
    }
}
