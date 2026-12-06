//! The Intervention Image 3 GD driver as InterventionBackend uses it: geometry of resize / scale /
//! scaleDown / cover / contain (RectangleResizer), gdImageCopyResampled and the GD encoders.

use image::{DynamicImage, ImageDecoder, ImageReader, Rgba, RgbaImage};
use std::path::Path;

/// gdAlphaMax
const ALPHA_MAX: f64 = 127.0;

/// A GD truecolor image: RGBA with GD alpha (0 opaque … 127 transparent) kept as RGBA8 (255 opaque)
#[derive(Clone)]
pub struct GdImage {
    /// The pixels.
    pub img: RgbaImage,
}

/// PHP round() (half away from zero) to int
fn php_round(f: f64) -> i64 {
    f.round() as i64
}

/// Rectangle size with a pivot (only what the modifiers need)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    /// Width.
    pub w: i64,
    /// Height.
    pub h: i64,
    /// Pivot X.
    pub x: i64,
    /// Pivot Y.
    pub y: i64,
}

impl Rect {
    /// A size with the pivot at 0, 0.
    pub fn new(w: i64, h: i64) -> Rect {
        Rect { w, h, x: 0, y: 0 }
    }
    fn aspect(&self) -> f64 {
        self.w as f64 / self.h as f64
    }
    fn fits_into(&self, w: i64, h: i64) -> bool {
        self.w <= w && self.h <= h
    }
    /// getProportionalWidth()/Height() of RectangleResizer with the given targets
    fn prop_w(&self, th: Option<i64>) -> i64 {
        match th {
            None => self.w,
            Some(h) => 1.max(php_round(h as f64 * self.aspect())),
        }
    }
    fn prop_h(&self, tw: Option<i64>) -> i64 {
        match tw {
            None => self.h,
            Some(w) => 1.max(php_round(w as f64 / self.aspect())),
        }
    }
    /// RectangleResizer::scale()
    pub fn scale(&self, tw: Option<i64>, th: Option<i64>) -> Rect {
        let mut r = Rect::new(self.w, self.h);
        match (tw, th) {
            (Some(w), Some(h)) => {
                r.w = self.prop_w(th).min(w);
                r.h = self.prop_h(tw).min(h);
            }
            (Some(w), None) => {
                r.w = w;
                r.h = self.prop_h(tw);
            }
            (None, Some(h)) => {
                r.w = self.prop_w(th);
                r.h = h;
            }
            (None, None) => {}
        }
        r
    }
    /// RectangleResizer::scaleDown()
    pub fn scale_down(&self, tw: Option<i64>, th: Option<i64>) -> Rect {
        let mut r = Rect::new(self.w, self.h);
        match (tw, th) {
            (Some(w), Some(h)) => {
                r.w = self.prop_w(th).min(w).min(self.w);
                r.h = self.prop_h(tw).min(h).min(self.h);
            }
            (Some(w), None) => {
                r.w = w.min(self.w);
                r.h = self.prop_h(tw).min(self.h);
            }
            (None, Some(h)) => {
                r.w = self.prop_w(th).min(self.w);
                r.h = h.min(self.h);
            }
            (None, None) => {}
        }
        r
    }
    /// RectangleResizer::contain() (to w×h)
    pub fn contain(&self, w: i64, h: i64) -> Rect {
        let mut r = Rect::new(w, self.prop_h(Some(w)));
        if !r.fits_into(w, h) {
            r = Rect::new(self.prop_w(Some(h)), h);
        }
        r
    }
    /// Rectangle::movePivot('center')
    fn center(&self) -> (i64, i64) {
        (php_round(self.w as f64 / 2.0), php_round(self.h as f64 / 2.0))
    }
    /// Rectangle::alignPivotTo($size, 'center')
    pub fn align_center_to(mut self, outer: Rect) -> Rect {
        let (rx, ry) = outer.center();
        let (sx, sy) = self.center();
        self.x = sx - rx;
        self.y = sy - ry;
        self
    }
}

/// CoverModifier::getCropSize(): the largest w:h rectangle inside the image, centred (pivot = offset)
pub fn cover_crop(src: Rect, w: i64, h: i64) -> Rect {
    let c = Rect::new(w, h).contain(src.w, src.h).align_center_to(src);
    // the pivot is the offset of the crop inside the image (relativePositionTo is negative)
    Rect { x: -c.x, y: -c.y, ..c }
}

/// ContainModifier::getCropSize(): where the scaled image sits on the w×h canvas
pub fn contain_place(src: Rect, w: i64, h: i64) -> Rect {
    let c = src.contain(w, h).align_center_to(Rect::new(w, h));
    Rect { x: -c.x, y: -c.y, ..c }
}

impl GdImage {
    /// ImageManager::read() with autoOrientation
    pub fn open(path: &Path) -> Option<GdImage> {
        let mut decoder = ImageReader::open(path).ok()?.with_guessed_format().ok()?.into_decoder().ok()?;
        let orientation = decoder.orientation().ok();
        let mut img = DynamicImage::from_decoder(decoder).ok()?;
        if let Some(o) = orientation {
            img.apply_orientation(o);
        }
        Some(GdImage { img: img.to_rgba8() })
    }

    /// Width in pixels.
    pub fn width(&self) -> i64 {
        self.img.width() as i64
    }
    /// Height in pixels.
    pub fn height(&self) -> i64 {
        self.img.height() as i64
    }
    /// The size of the image.
    pub fn size(&self) -> Rect {
        Rect::new(self.width(), self.height())
    }

    /// Cloner::cloneEmpty(): transparent canvas
    fn empty(w: i64, h: i64, bg: Rgba<u8>) -> RgbaImage {
        RgbaImage::from_pixel(w.max(1) as u32, h.max(1) as u32, bg)
    }

    /// ResizeModifier: resize(w, h)
    pub fn resize(&self, w: i64, h: i64) -> GdImage {
        let mut dst = Self::empty(w, h, Rgba([255, 255, 255, 0]));
        copy_resampled(&mut dst, &self.img, 0, 0, 0, 0, w, h, self.width(), self.height(), false);
        GdImage { img: dst }
    }

    /// CoverModifier: cover(w, h, 'center')
    pub fn cover(&self, w: i64, h: i64) -> GdImage {
        let crop = cover_crop(self.size(), w, h);
        let mut dst = Self::empty(w, h, Rgba([255, 255, 255, 0]));
        copy_resampled(&mut dst, &self.img, 0, 0, crop.x, crop.y, w, h, crop.w, crop.h, false);
        GdImage { img: dst }
    }

    /// ContainModifier: contain(w, h, $bg, 'center')
    pub fn contain(&self, w: i64, h: i64, bg: Rgba<u8>) -> GdImage {
        let place = contain_place(self.size(), w, h);
        let mut dst = Self::empty(w, h, bg);
        // the image area is made transparent, then the image is blended onto it
        for y in place.y.max(0)..(place.y + place.h).min(h) {
            for x in place.x.max(0)..(place.x + place.w).min(w) {
                dst.put_pixel(x as u32, y as u32, Rgba([255, 255, 255, 0]));
            }
        }
        copy_resampled(&mut dst, &self.img, place.x, place.y, 0, 0, place.w, place.h, self.width(), self.height(), true);
        GdImage { img: dst }
    }

    /// GD JpegEncoder (blended on white) / PngEncoder / GifEncoder / WebpEncoder by extension
    pub fn encode(&self, extension: &str, quality: i64) -> Option<Vec<u8>> {
        let mut out = std::io::Cursor::new(Vec::new());
        match extension.to_ascii_lowercase().as_str() {
            "jpg" | "jpeg" | "jfif" => {
                let rgb = image::RgbImage::from_fn(self.img.width(), self.img.height(), |x, y| {
                    let p = self.img.get_pixel(x, y);
                    let a = p[3] as f64 / 255.0;
                    let blend = |c: u8| (c as f64 * a + 255.0 * (1.0 - a)).round().clamp(0.0, 255.0) as u8;
                    image::Rgb([blend(p[0]), blend(p[1]), blend(p[2])])
                });
                let q = quality.clamp(1, 100) as u8;
                image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, q).encode_image(&rgb).ok()?;
            }
            "png" => {
                DynamicImage::ImageRgba8(self.img.clone()).write_to(&mut out, image::ImageFormat::Png).ok()?;
            }
            "gif" => {
                DynamicImage::ImageRgba8(self.img.clone()).write_to(&mut out, image::ImageFormat::Gif).ok()?;
            }
            "webp" => {
                DynamicImage::ImageRgba8(self.img.clone()).write_to(&mut out, image::ImageFormat::WebP).ok()?;
            }
            // imagebmp(): 24-bit, without alpha
            "bmp" => {
                DynamicImage::ImageRgba8(self.img.clone()).to_rgb8().write_to(&mut out, image::ImageFormat::Bmp).ok()?;
            }
            _ => return None,
        }
        Some(out.into_inner())
    }
}

/// gdImageCopyResampled() for truecolor images (area averaging with alpha weighting)
#[allow(clippy::too_many_arguments)]
fn copy_resampled(dst: &mut RgbaImage, src: &RgbaImage, dst_x: i64, dst_y: i64, src_x: i64, src_y: i64, dst_w: i64, dst_h: i64, src_w: i64, src_h: i64, blend: bool) {
    let (sw, sh) = (src.width() as i64, src.height() as i64);
    let (dw, dh) = (dst.width() as i64, dst.height() as i64);
    let floor = |f: f64| f.floor();
    for y in dst_y..dst_y + dst_h {
        for x in dst_x..dst_x + dst_w {
            let (mut red, mut green, mut blue, mut alpha) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
            let (mut alpha_sum, mut contrib_sum, mut spixels) = (0.0f64, 0.0f64, 0.0f64);
            let sy1 = (y - dst_y) as f64 * src_h as f64 / dst_h as f64;
            let sy2 = (y + 1 - dst_y) as f64 * src_h as f64 / dst_h as f64;
            let mut sy = sy1;
            loop {
                let yportion;
                if floor(sy) == floor(sy1) {
                    let mut yp = 1.0 - (sy - floor(sy));
                    if yp > sy2 - sy1 {
                        yp = sy2 - sy1;
                    }
                    yportion = yp;
                    sy = floor(sy);
                } else if sy == floor(sy2) {
                    yportion = sy2 - floor(sy2);
                } else {
                    yportion = 1.0;
                }
                let sx1 = (x - dst_x) as f64 * src_w as f64 / dst_w as f64;
                let sx2 = (x + 1 - dst_x) as f64 * src_w as f64 / dst_w as f64;
                let mut sx = sx1;
                loop {
                    let xportion;
                    if floor(sx) == floor(sx1) {
                        let mut xp = 1.0 - (sx - floor(sx));
                        if xp > sx2 - sx1 {
                            xp = sx2 - sx1;
                        }
                        xportion = xp;
                        sx = floor(sx);
                    } else if sx == floor(sx2) {
                        xportion = sx2 - floor(sx2);
                    } else {
                        xportion = 1.0;
                    }
                    let pcontribution = xportion * yportion;
                    let px = (sx as i64 + src_x).clamp(0, sw - 1) as u32;
                    let py = (sy as i64 + src_y).clamp(0, sh - 1) as u32;
                    let p = src.get_pixel(px, py);
                    let ga = gd_alpha(p[3]);
                    let alpha_factor = (ALPHA_MAX - ga) * pcontribution;
                    red += p[0] as f64 * alpha_factor;
                    green += p[1] as f64 * alpha_factor;
                    blue += p[2] as f64 * alpha_factor;
                    alpha += ga * pcontribution;
                    alpha_sum += alpha_factor;
                    contrib_sum += pcontribution;
                    spixels += xportion * yportion;
                    sx += 1.0;
                    if sx >= sx2 {
                        break;
                    }
                }
                sy += 1.0;
                if sy >= sy2 {
                    break;
                }
            }
            if spixels != 0.0 {
                red /= spixels;
                green /= spixels;
                blue /= spixels;
                alpha /= spixels;
            }
            if alpha_sum != 0.0 {
                if contrib_sum != 0.0 {
                    alpha_sum /= contrib_sum;
                }
                red /= alpha_sum;
                green /= alpha_sum;
                blue /= alpha_sum;
            }
            let c = |v: f64| v.clamp(0.0, 255.0) as i64;
            let a = alpha.min(ALPHA_MAX) as i64;
            if x < 0 || y < 0 || x >= dw || y >= dh {
                continue;
            }
            let mut out = Rgba([c(red) as u8, c(green) as u8, c(blue) as u8, rgba_alpha(a)]);
            if blend {
                out = alpha_blend(*dst.get_pixel(x as u32, y as u32), out);
            }
            dst.put_pixel(x as u32, y as u32, out);
        }
    }
}

/// RGBA alpha (255 opaque) → GD alpha (0 opaque … 127 transparent)
fn gd_alpha(a: u8) -> f64 {
    (127 - (a as i64 >> 1)) as f64
}

/// GD alpha → PNG alpha as gd_png writes it
fn rgba_alpha(gd: i64) -> u8 {
    (255 - ((gd << 1) + (gd >> 6))).clamp(0, 255) as u8
}

/// gdAlphaBlend(dst, src)
fn alpha_blend(dst: Rgba<u8>, src: Rgba<u8>) -> Rgba<u8> {
    let src_alpha = gd_alpha(src[3]) as i64;
    if src_alpha == 0 {
        return src;
    }
    let dst_alpha = gd_alpha(dst[3]) as i64;
    if src_alpha == 127 {
        return dst;
    }
    if dst_alpha == 127 {
        return src;
    }
    let src_weight = 127 - src_alpha;
    let dst_weight = (127 - dst_alpha) * src_alpha / 127;
    let tot_weight = src_weight + dst_weight;
    let alpha = src_alpha * dst_alpha / 127;
    let ch = |s: u8, d: u8| ((s as i64 * src_weight + d as i64 * dst_weight) / tot_weight) as u8;
    Rgba([ch(src[0], dst[0]), ch(src[1], dst[1]), ch(src[2], dst[2]), rgba_alpha(alpha)])
}

/// The frames of an animated GIF (Intervention's GD decoder with decodeAnimation, the default): each frame
/// on the full canvas with its delay in 1/100 s, and the loop count (0: forever). None for any other file
/// or a GIF of one frame.
pub struct Animation {
    /// The frames and their delays (1/100 s).
    pub frames: Vec<(GdImage, u16)>,
    /// The loop count (0: forever).
    pub loops: u16,
}

/// The frames of the animated GIF at `path`.
pub fn open_animation(path: &Path) -> Option<Animation> {
    use image::AnimationDecoder;
    let mut head = [0u8; 6];
    std::io::Read::read_exact(&mut std::fs::File::open(path).ok()?, &mut head).ok()?;
    if &head[..3] != b"GIF" {
        return None;
    }
    let data = std::fs::read(path).ok()?;
    let decoder = image::codecs::gif::GifDecoder::new(std::io::Cursor::new(&data)).ok()?;
    let mut frames = vec![];
    for f in decoder.into_frames() {
        let f = f.ok()?;
        let (n, d) = f.delay().numer_denom_ms();
        let cs = if d == 0 { 0 } else { (n as f64 / d as f64 / 10.0).round() as u16 };
        frames.push((GdImage { img: f.into_buffer() }, cs));
    }
    if frames.len() < 2 {
        return None;
    }
    Some(Animation { frames, loops: gif_loops(&data) })
}

/// The NETSCAPE2.0 loop count of a GIF (0: forever, also without the extension)
fn gif_loops(data: &[u8]) -> u16 {
    data.windows(11).position(|w| w == b"NETSCAPE2.0").and_then(|i| data.get(i + 13..i + 15)).map(|b| u16::from_le_bytes([b[0], b[1]])).unwrap_or(0)
}

/// Intervention's GifEncoder of an animated image: every frame with its delay and the loop count
pub fn encode_animation(anim: &Animation) -> Option<Vec<u8>> {
    use image::codecs::gif::{GifEncoder, Repeat};
    let mut out = vec![];
    {
        let mut enc = GifEncoder::new(&mut out);
        enc.set_repeat(if anim.loops == 0 { Repeat::Infinite } else { Repeat::Finite(anim.loops) }).ok()?;
        for (img, cs) in &anim.frames {
            let delay = image::Delay::from_numer_denom_ms(*cs as u32 * 10, 1);
            enc.encode_frame(image::Frame::from_parts(img.img.clone(), 0, 0, delay)).ok()?;
        }
    }
    Some(out)
}

/// Width/height of an image file as InterventionBackend reports them (after auto-orientation)
pub fn dimensions(path: &Path) -> Option<(i64, i64)> {
    let mut decoder = ImageReader::open(path).ok()?.with_guessed_format().ok()?.into_decoder().ok()?;
    let (w, h) = decoder.dimensions();
    let swap = matches!(
        decoder.orientation().ok(),
        Some(
            image::metadata::Orientation::Rotate90
                | image::metadata::Orientation::Rotate270
                | image::metadata::Orientation::Rotate90FlipH
                | image::metadata::Orientation::Rotate270FlipH
        )
    );
    Some(if swap { (h as i64, w as i64) } else { (w as i64, h as i64) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn geometry() {
        let src = Rect::new(400, 300);
        assert_eq!(src.scale(Some(150), None), Rect::new(150, 113));
        assert_eq!(src.scale_down(Some(100), Some(100)), Rect::new(100, 75));
        let c = cover_crop(src, 100, 80);
        assert_eq!((c.w, c.h, c.x, c.y), (375, 300, 12, 0));
        let p = contain_place(src, 120, 120);
        assert_eq!((p.w, p.h, p.x, p.y), (120, 90, 0, 15));
    }
}
