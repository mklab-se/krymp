//! A decoded image: 8-bit RGBA pixels with straight (not premultiplied) alpha.

use fast_image_resize as fir;

use crate::{Error, Result};

/// A decoded image, already turned upright (EXIF orientation applied).
pub struct Picture {
    pub width: u32,
    pub height: u32,
    /// `width * height * 4` bytes, RGBA, straight alpha.
    pub rgba: Vec<u8>,
    /// The ICC colour profile the pixel values are in, if the source had one.
    pub icc: Option<Vec<u8>>,
}

impl Picture {
    /// Whether any pixel is at least partly see-through.
    // Only the HEIC encoder asks, and that exists on macOS alone.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub fn has_alpha(&self) -> bool {
        self.rgba.as_chunks::<4>().0.iter().any(|p| p[3] != 255)
    }

    /// The pixels as opaque RGB, with see-through areas laid over `background`.
    pub fn flattened_rgb(&self, background: [u8; 3]) -> Vec<u8> {
        let mut rgb = Vec::with_capacity(self.rgba.len() / 4 * 3);
        for p in self.rgba.as_chunks::<4>().0.iter() {
            let a = p[3] as u32;
            for c in 0..3 {
                let v = (p[c] as u32 * a + background[c] as u32 * (255 - a) + 127) / 255;
                rgb.push(v as u8);
            }
        }
        rgb
    }

    /// Scale to exactly `width` x `height` with a Lanczos filter. Colour is
    /// weighted by alpha, so see-through pixels do not bleed into edges.
    pub fn resized(self, width: u32, height: u32) -> Result<Picture> {
        let err = |e: &dyn std::fmt::Display| Error::Encode(format!("resize failed: {e}"));
        let src = fir::images::Image::from_vec_u8(
            self.width,
            self.height,
            self.rgba,
            fir::PixelType::U8x4,
        )
        .map_err(|e| err(&e))?;
        let mut dst = fir::images::Image::new(width, height, fir::PixelType::U8x4);
        let options = fir::ResizeOptions::new()
            .resize_alg(fir::ResizeAlg::Convolution(fir::FilterType::Lanczos3))
            .use_alpha(true);
        fir::Resizer::new()
            .resize(&src, &mut dst, &options)
            .map_err(|e| err(&e))?;
        Ok(Picture {
            width,
            height,
            rgba: dst.into_vec(),
            icc: self.icc,
        })
    }
}
