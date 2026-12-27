use std::io::Cursor;

pub fn raster_from_png(png_bytes: &[u8], target_width: u16) -> Result<Vec<u8>, String> {
    let img = image::load(Cursor::new(png_bytes), image::ImageFormat::Png)
        .map_err(|e| format!("Failed to decode PNG: {}", e))?;
    let gray = img.to_luma8();
    let (w, h) = gray.dimensions();
    if w == 0 || h == 0 {
        return Err("Rendered receipt image is empty".into());
    }

    let scaled_h = if w == target_width as u32 {
        h
    } else {
        ((h as f32) * (target_width as f32 / w as f32))
            .round()
            .max(1.0) as u32
    };
    let scaled_h = scaled_h.min(u16::MAX as u32);
    let resized = if w != target_width as u32 || scaled_h != h {
        Some(image::imageops::resize(
            &gray,
            target_width as u32,
            scaled_h,
            image::imageops::FilterType::Triangle,
        ))
    } else {
        None
    };
    let gray_ref: &image::GrayImage = resized.as_ref().unwrap_or(&gray);
    let (rw, rh) = (gray_ref.width(), gray_ref.height());

    // Convert to 1-bit rows (MSB left). Threshold 180: darker => print dot.
    let width_bytes = ((rw + 7) / 8) as usize;
    let mut raster = vec![0u8; width_bytes * rh as usize];
    for y in 0..rh {
        for x in 0..rw {
            let pixel = gray_ref.get_pixel(x, y)[0];
            let black = pixel < 180;
            if black {
                let idx = (y as usize * width_bytes) + (x as usize / 8);
                let bit = 7 - (x % 8);
                raster[idx] |= 1 << bit;
            }
        }
    }

    // GS v 0 raster bit image: 1D 76 30 m xL xH yL yH data
    // m=0 normal
    let x_l = (width_bytes & 0xFF) as u8;
    let x_h = ((width_bytes >> 8) & 0xFF) as u8;
    let y_l = ((rh as usize) & 0xFF) as u8;
    let y_h = (((rh as usize) >> 8) & 0xFF) as u8;
    let mut out = Vec::with_capacity(8 + raster.len());
    out.extend_from_slice(&[0x1D, 0x76, 0x30, 0x00, x_l, x_h, y_l, y_h]);
    out.extend_from_slice(&raster);
    Ok(out)
}

pub fn build_android_raster_payload(
    png_base64: &str,
    paper_width_mm: u8,
    feed_lines: Option<u8>,
    cut: bool,
) -> Result<Vec<u8>, String> {
    let png_bytes = crate::printing::bytes_from_base64(png_base64)?;
    let target_width = if paper_width_mm == 58 { 384 } else { 576 };
    let raster = raster_from_png(&png_bytes, target_width)?;
    let mut out = Vec::with_capacity(raster.len() + 16);
    out.extend_from_slice(&[0x1B, 0x40]);
    out.extend_from_slice(&raster);
    if let Some(feed) = feed_lines {
        if feed > 0 {
            out.extend_from_slice(&[0x1B, 0x64, feed.min(10)]);
        }
    }
    if cut {
        out.extend_from_slice(&[0x1D, 0x56, 0x00]);
    }
    Ok(out)
}

fn ascii_only(value: &str) -> String {
    value
        .chars()
        .map(|c| {
            if c.is_ascii_graphic() || c == ' ' {
                c
            } else {
                '?'
            }
        })
        .collect()
}

pub fn ascii_test_receipt_bytes(
    printer_name: &str,
    status: &str,
    date_time: &str,
    paper_width_mm: u8,
) -> Vec<u8> {
    let dashes = if paper_width_mm == 58 { 30 } else { 40 };
    let mut out: Vec<u8> = Vec::new();
    out.extend_from_slice(&[0x1B, 0x40]);
    out.extend_from_slice(&[0x1B, 0x61, 0x01, 0x1B, 0x45, 0x01]);
    out.extend_from_slice(b"MINI MART POS\nBLUETOOTH TEST\n");
    out.extend_from_slice(&[0x1B, 0x45, 0x00]);
    out.extend_from_slice(format!("PRINTER: {}\n", ascii_only(printer_name)).as_bytes());
    out.extend_from_slice(format!("STATUS: {}\n", ascii_only(status)).as_bytes());
    out.extend_from_slice(format!("TIME: {}\n", ascii_only(date_time)).as_bytes());
    out.extend_from_slice(format!("{}\n", "-".repeat(dashes)).as_bytes());
    out.extend_from_slice(&[0x1B, 0x61, 0x00]);
    out.extend_from_slice(&[0x1B, 0x64, 0x03]);
    out.extend_from_slice(&[0x1D, 0x56, 0x42, 0x00]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{GrayImage, Luma};

    #[test]
    fn rasterizes_black_pixel() {
        let mut img: GrayImage = GrayImage::from_pixel(8, 1, Luma([255u8]));
        img.put_pixel(0, 0, Luma([0u8]));
        let mut png = Cursor::new(Vec::new());
        image::DynamicImage::ImageLuma8(img)
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        let bytes = raster_from_png(png.get_ref(), 8).unwrap();
        assert_eq!(&bytes[0..8], &[0x1D, 0x76, 0x30, 0x00, 1, 0, 1, 0]);
        assert_eq!(bytes[8], 0x80);
    }

    #[test]
    fn raster_resizes_to_target_width() {
        let img: GrayImage = GrayImage::from_pixel(16, 2, Luma([0u8]));
        let mut png = Cursor::new(Vec::new());
        image::DynamicImage::ImageLuma8(img)
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        let bytes = raster_from_png(png.get_ref(), 8).unwrap();
        // width bytes = 1, height should scale to 1
        assert_eq!(bytes[4], 1); // xL
        assert_eq!(bytes[6], 1); // yL
    }

    #[test]
    fn raster_caps_height_for_gs_v0() {
        let img: GrayImage = GrayImage::from_pixel(4, 70000, Luma([0u8]));
        let mut png = Cursor::new(Vec::new());
        image::DynamicImage::ImageLuma8(img)
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        let bytes = raster_from_png(png.get_ref(), 4).unwrap();
        assert_eq!(bytes[6], 0xFF);
        assert_eq!(bytes[7], 0xFF);
        assert_eq!(bytes.len(), 8 + 65535);
    }

    #[test]
    fn android_payload_initializes_and_appends_feed_and_cut() {
        let img: GrayImage = GrayImage::from_pixel(8, 2, Luma([0u8]));
        let mut png = Cursor::new(Vec::new());
        image::DynamicImage::ImageLuma8(img)
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        let b64 = crate::printing::encode_base64(png.get_ref());
        let payload = build_android_raster_payload(&b64, 58, Some(2), true).unwrap();
        assert_eq!(&payload[0..2], &[0x1B, 0x40]);
        assert_eq!(&payload[2..6], &[0x1D, 0x76, 0x30, 0x00]);
        assert_eq!(
            &payload[payload.len() - 6..],
            &[0x1B, 0x64, 0x02, 0x1D, 0x56, 0x00]
        );
    }

    #[test]
    fn ascii_test_receipt_is_plain_ascii_with_required_markers() {
        let bytes = ascii_test_receipt_bytes(
            "XT4131A-14D5 / မြန်မာ",
            "CONNECTED",
            "2026-12-27 12:00:00",
            80,
        );
        assert!(bytes.is_ascii());
        let text = String::from_utf8(bytes).unwrap();
        assert!(text.contains("MINI MART POS"));
        assert!(text.contains("BLUETOOTH TEST"));
        assert!(text.contains("XT4131A-14D5"));
        assert!(text.contains("CONNECTED"));
        assert!(text.contains("2026-12-27 12:00:00"));
        assert!(text.contains(&"-".repeat(40)));
    }
}
