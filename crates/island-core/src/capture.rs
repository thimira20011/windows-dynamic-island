//! Zero-unsafe Phase 6 capture domain types, color conversions, QR decoding, and GIF encoding.

use std::io::Write;

use serde::{Deserialize, Serialize};

use crate::error::{IslandError, Result};

/// Interactive capture overlay tool mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CaptureMode {
    Area,
    Fullscreen,
    Ocr,
    Qr,
    Color,
    RecordRegion,
}

/// Output format for the native screen recorder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RecordingFormat {
    Mp4,
    Gif,
}

impl RecordingFormat {
    #[must_use]
    pub const fn extension(self) -> &'static str {
        match self {
            Self::Mp4 => "mp4",
            Self::Gif => "gif",
        }
    }

    #[must_use]
    pub const fn badge(self) -> &'static str {
        match self {
            Self::Mp4 => "MP4",
            Self::Gif => "GIF",
        }
    }
}

/// Pixel rectangle inside a captured monitor buffer (physical pixels).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureRect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

impl CaptureRect {
    /// Clamps the rectangle safely within `[0..max_w, 0..max_h]`. Returns `None` if empty.
    #[must_use]
    pub fn clamp_to_bounds(self, max_w: u32, max_h: u32) -> Option<Self> {
        if max_w == 0 || max_h == 0 || self.width == 0 || self.height == 0 {
            return None;
        }
        let x0 = self.x.clamp(0, max_w as i32) as u32;
        let y0 = self.y.clamp(0, max_h as i32) as u32;
        let x1 = self
            .x
            .saturating_add(self.width as i32)
            .clamp(0, max_w as i32) as u32;
        let y1 = self
            .y
            .saturating_add(self.height as i32)
            .clamp(0, max_h as i32) as u32;
        let w = x1.saturating_sub(x0);
        let h = y1.saturating_sub(y0);
        if w == 0 || h == 0 {
            return None;
        }
        Some(Self {
            x: x0 as i32,
            y: y0 as i32,
            width: w,
            height: h,
        })
    }

    /// Clamps and aligns dimensions to even multiples of 2 (`>= 16x16`) as required by H.264 encoders.
    #[must_use]
    pub fn aligned_for_video(self, max_w: u32, max_h: u32) -> Option<Self> {
        let clamped = self.clamp_to_bounds(max_w, max_h)?;
        let w = (clamped.width & !1).min(max_w & !1);
        let h = (clamped.height & !1).min(max_h & !1);
        if w < 16 || h < 16 {
            return None;
        }
        Some(Self {
            x: clamped.x,
            y: clamped.y,
            width: w,
            height: h,
        })
    }
}

/// 8-bit sRGB pixel color with exact HEX, RGB, and HSL formatters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RgbColor {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl RgbColor {
    #[must_use]
    pub fn to_hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }

    #[must_use]
    pub fn to_rgb_string(self) -> String {
        format!("rgb({}, {}, {})", self.r, self.g, self.b)
    }

    #[must_use]
    pub fn to_hsl_string(self) -> String {
        let r = f64::from(self.r) / 255.0;
        let g = f64::from(self.g) / 255.0;
        let b = f64::from(self.b) / 255.0;

        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let l = (max + min) * 0.5;
        let delta = max - min;

        let (h, s) = if delta.abs() < 1e-9 {
            (0.0, 0.0)
        } else {
            let s = if l > 0.5 {
                delta / (2.0 - max - min)
            } else {
                delta / (max + min)
            };
            let raw_h = if (max - r).abs() < 1e-9 {
                ((g - b) / delta) + if g < b { 6.0 } else { 0.0 }
            } else if (max - g).abs() < 1e-9 {
                ((b - r) / delta) + 2.0
            } else {
                ((r - g) / delta) + 4.0
            };
            (raw_h * 60.0, s)
        };

        let h_deg = h.round().rem_euclid(360.0) as u16;
        let s_pct = (s * 100.0).round().clamp(0.0, 100.0) as u8;
        let l_pct = (l * 100.0).round().clamp(0.0, 100.0) as u8;
        format!("hsl({h_deg}, {s_pct}%, {l_pct}%)")
    }
}

/// Persisted color swatch picked via the screen Color Picker loupe.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ColorSwatch {
    pub id: i64,
    pub hex: String,
    pub rgb: String,
    pub hsl: String,
    pub created_at: i64,
}

/// Frozen monitor snapshot payload handed to the borderless fullscreen capture overlay.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureSession {
    pub mode: CaptureMode,
    pub width: u32,
    pub height: u32,
    pub monitor_left: i32,
    pub monitor_top: i32,
    pub dpi_scale: f32,
    pub image_data_url: String,
    pub recent_swatches: Vec<ColorSwatch>,
}

/// Decoded QR code payload returned by the scanner.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QrScanResult {
    pub payload: String,
    pub is_url: bool,
}

/// Active screen recording status mirrored in the UI and compact pill.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordingStatus {
    pub active: bool,
    pub elapsed_secs: u64,
    pub format: String,
    pub output_path: Option<String>,
}

/// Decodes the first QR code found inside a tight `width x height` 32-bit BGRA pixel slice.
#[must_use]
pub fn decode_qr_from_bgra(width: u32, height: u32, bgra: &[u8]) -> Option<QrScanResult> {
    let expected = (width as usize)
        .checked_mul(height as usize)?
        .checked_mul(4)?;
    if width < 16 || height < 16 || bgra.len() < expected {
        return None;
    }

    let mut luma = Vec::with_capacity((width as usize) * (height as usize));
    for px in bgra[..expected].chunks_exact(4) {
        let b = u32::from(px[0]);
        let g = u32::from(px[1]);
        let r = u32::from(px[2]);
        // Integer Rec.601 luma approximation: (77*R + 150*G + 29*B) >> 8.
        luma.push(((77 * r + 150 * g + 29 * b) >> 8) as u8);
    }

    decode_qr_from_luma(width, height, &luma)
}

/// Decodes the first QR code found inside a `width x height` 8-bit grayscale buffer.
#[must_use]
pub fn decode_qr_from_luma(width: u32, height: u32, luma: &[u8]) -> Option<QrScanResult> {
    let w = usize::try_from(width).ok()?;
    let h = usize::try_from(height).ok()?;
    if w < 16 || h < 16 || luma.len() < w.checked_mul(h)? {
        return None;
    }

    let mut prepared = rqrr::PreparedImage::prepare_from_greyscale(w, h, |x, y| luma[y * w + x]);
    for grid in prepared.detect_grids() {
        if let Ok((_meta, content)) = grid.decode() {
            let trimmed = content.trim().to_owned();
            if !trimmed.is_empty() {
                let lower = trimmed.to_ascii_lowercase();
                let is_url = lower.starts_with("https://") || lower.starts_with("http://");
                return Some(QrScanResult {
                    payload: trimmed,
                    is_url,
                });
            }
        }
    }
    None
}

/// Encodes a sequence of `width x height` RGBA frames into a looping GIF89a stream.
///
/// `delay_cs` is the inter-frame delay in centiseconds (e.g. `10` = 10 FPS).
///
/// # Errors
///
/// Returns [`IslandError::InvalidInput`] on empty/mismatched dimensions or an I/O/encoding error.
pub fn encode_gif_from_rgba_frames<W: Write>(
    writer: W,
    width: u16,
    height: u16,
    delay_cs: u16,
    frames_rgba: &[Vec<u8>],
) -> Result<()> {
    if width == 0 || height == 0 || frames_rgba.is_empty() {
        return Err(IslandError::InvalidInput(
            "gif encoder requires non-zero dimensions and at least one frame".into(),
        ));
    }
    let expected = usize::from(width) * usize::from(height) * 4;
    let mut encoder = gif::Encoder::new(writer, width, height, &[])
        .map_err(|e| IslandError::InvalidInput(format!("gif header failed: {e}")))?;
    encoder
        .set_repeat(gif::Repeat::Infinite)
        .map_err(|e| IslandError::InvalidInput(format!("gif repeat failed: {e}")))?;

    for raw in frames_rgba {
        if raw.len() != expected {
            return Err(IslandError::InvalidInput(
                "gif frame byte length does not match width * height * 4".into(),
            ));
        }
        let mut pixels = raw.clone();
        // shortcut: NeuQuant speed=10 gives fast real-time palette quantization without bundling gifski;
        // upgrade to per-frame palette optimization only if 60fps high-bitrate GIFs are requested.
        let mut frame = gif::Frame::from_rgba_speed(width, height, &mut pixels, 10);
        frame.delay = delay_cs.max(2);
        encoder
            .write_frame(&frame)
            .map_err(|e| IslandError::InvalidInput(format!("gif frame write failed: {e}")))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rgb_color_formats_hex_rgb_and_hsl_accurately() {
        let emerald = RgbColor {
            r: 52,
            g: 211,
            b: 153,
        };
        assert_eq!(emerald.to_hex(), "#34D399");
        assert_eq!(emerald.to_rgb_string(), "rgb(52, 211, 153)");
        assert_eq!(emerald.to_hsl_string(), "hsl(158, 64%, 52%)");

        let black = RgbColor { r: 0, g: 0, b: 0 };
        assert_eq!(black.to_hex(), "#000000");
        assert_eq!(black.to_hsl_string(), "hsl(0, 0%, 0%)");

        let red = RgbColor { r: 255, g: 0, b: 0 };
        assert_eq!(red.to_hsl_string(), "hsl(0, 100%, 50%)");
    }

    #[test]
    fn capture_rect_clamps_and_aligns_even_video_dimensions() {
        let r = CaptureRect {
            x: -10,
            y: 5,
            width: 2005,
            height: 1091,
        };
        let clamped = r.clamp_to_bounds(1920, 1080);
        assert_eq!(
            clamped,
            Some(CaptureRect {
                x: 0,
                y: 5,
                width: 1920,
                height: 1075,
            })
        );

        let aligned = r.aligned_for_video(1920, 1080);
        assert_eq!(
            aligned,
            Some(CaptureRect {
                x: 0,
                y: 5,
                width: 1920,
                height: 1074,
            })
        );

        let tiny = CaptureRect {
            x: 0,
            y: 0,
            width: 8,
            height: 8,
        };
        assert_eq!(tiny.aligned_for_video(1920, 1080), None);
    }

    #[test]
    fn blank_image_returns_none_for_qr_and_gif_encoder_emits_valid_gif89a() -> Result<()> {
        let blank = vec![255u8; 64 * 64 * 4];
        assert!(decode_qr_from_bgra(64, 64, &blank).is_none());

        let frame1 = [0x34, 0xD3, 0x99, 0xFF].repeat(4 * 4);
        let frame2 = [0x38, 0xBD, 0xF8, 0xFF].repeat(4 * 4);
        let mut out = Vec::new();
        encode_gif_from_rgba_frames(&mut out, 4, 4, 10, &[frame1, frame2])?;
        assert!(out.starts_with(b"GIF89a"));
        assert!(out.len() > 24);
        Ok(())
    }
}
