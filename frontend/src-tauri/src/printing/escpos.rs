use std::io::Cursor;

pub fn raster_from_png(png_bytes: &[u8], target_width: u16) -> Result<Vec<u8>, String> {
    let img = image::load(Cursor::new(png_bytes), image::ImageFormat::Png)
        .map_err(|e| format!("Failed to decode PNG: {}", e))?;
    let gray = img.to_luma8();
    let (w, h) = gray.dimensions();
    if w == 0 || h == 0 {
        return Err("Rendered receipt image is empty".into());
    }

    // Resize to target width if needed, preserving aspect ratio.
    let resized = if w != target_width as u32 {
        let new_h = ((h as f32) * (target_width as f32 / w as f32))
            .round()
            .max(1.0) as u32;
        Some(image::imageops::resize(
            &gray,
            target_width as u32,
            new_h,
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
}
