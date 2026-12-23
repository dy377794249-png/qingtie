use std::io::Cursor;

use image::{ImageFormat, RgbaImage};

pub const MAX_PIXELS: u64 = 64_000_000;

pub fn decode_to_rgba(bytes: &[u8]) -> Option<(Vec<u8>, u32, u32)> {
    let img = image::load_from_memory(bytes).ok()?;
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    if w == 0 || h == 0 || (w as u64) * (h as u64) > MAX_PIXELS {
        return None;
    }
    Some((rgba.into_raw(), w, h))
}

pub fn encode_png(rgba: &[u8], w: u32, h: u32) -> Option<Vec<u8>> {
    let img = RgbaImage::from_raw(w, h, rgba.to_vec())?;
    let dynimg = image::DynamicImage::ImageRgba8(img);
    let mut out = Cursor::new(Vec::new());
    dynimg.write_to(&mut out, ImageFormat::Png).ok()?;
    Some(out.into_inner())
}

/// 等比缩到 max_w × max_h 以内，返回 RGBA 原始像素
pub fn thumbnail_rgba(
    rgba: &[u8],
    w: u32,
    h: u32,
    max_w: u32,
    max_h: u32,
) -> Option<(Vec<u8>, u32, u32)> {
    if w == 0 || h == 0 || max_w == 0 || max_h == 0 {
        return None;
    }
    let img = RgbaImage::from_raw(w, h, rgba.to_vec())?;
    let thumb = image::imageops::thumbnail(&img, max_w, max_h);
    let (tw, th) = thumb.dimensions();
    Some((thumb.into_raw(), tw, th))
}

fn u32_at(b: &[u8], off: usize) -> Option<u32> {
    let s = b.get(off..off + 4)?;
    Some(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn i32_at(b: &[u8], off: usize) -> Option<i32> {
    let s = b.get(off..off + 4)?;
    Some(i32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn u16_at(b: &[u8], off: usize) -> Option<u16> {
    let s = b.get(off..off + 2)?;
    Some(u16::from_le_bytes([s[0], s[1]]))
}

fn extract_mask(px: u32, mask: u32) -> u8 {
    if mask == 0 {
        return 0;
    }
    let shift = mask.trailing_zeros();
    let max = mask >> shift;
    if max == 0 {
        return 0;
    }
    let v = (px >> shift) & max;
    if max == 0xFF {
        v as u8
    } else {
        ((v as u64 * 255 + (max as u64) / 2) / max as u64) as u8
    }
}

/// 解码常见 CF_DIB / CF_DIBV5（32/24/16/8/4 bpp，BI_RGB 与 BI_BITFIELDS）为 RGBA。
/// 不支持或损坏时返回 None，由调用方回退旧版 .dib 存储与粘贴路径。
pub fn dib_to_rgba(dib: &[u8]) -> Option<(Vec<u8>, u32, u32)> {
    if dib.len() < 40 {
        return None;
    }
    let bi_size = u32_at(dib, 0)? as usize;
    if bi_size < 40 || bi_size > dib.len() {
        return None;
    }
    let width = i32_at(dib, 4)?;
    let height = i32_at(dib, 8)?;
    let planes = u16_at(dib, 12)?;
    let bpp = u16_at(dib, 14)?;
    let comp = u32_at(dib, 16)?;
    let clr_used = u32_at(dib, 32)?;
    if width <= 0 || height == 0 || planes != 1 {
        return None;
    }
    let w = width as u32;
    let abs_h = height.unsigned_abs();
    if w > 30000 || abs_h > 30000 || (w as u64) * (abs_h as u64) > MAX_PIXELS {
        return None;
    }
    let top_down = height < 0;
    let rows = abs_h as usize;

    let (mut rmask, mut gmask, mut bmask, mut amask) = (0u32, 0u32, 0u32, 0u32);
    let mut pix_off = bi_size;
    if comp == 3 || comp == 6 {
        if bi_size >= 56 {
            rmask = u32_at(dib, 40)?;
            gmask = u32_at(dib, 44)?;
            bmask = u32_at(dib, 48)?;
            amask = if bi_size >= 56 { u32_at(dib, 52)? } else { 0 };
        } else {
            // BITMAPINFOHEADER + 紧随其后的颜色掩码
            rmask = u32_at(dib, bi_size)?;
            gmask = u32_at(dib, bi_size + 4)?;
            bmask = u32_at(dib, bi_size + 8)?;
            if comp == 6 {
                amask = u32_at(dib, bi_size + 12)?;
                pix_off += 16;
            } else {
                pix_off += 12;
            }
        }
    } else if comp != 0 {
        return None;
    }

    let mut palette: Vec<u8> = Vec::new();
    if bpp <= 8 {
        let entries = if clr_used != 0 {
            clr_used as usize
        } else {
            1usize << bpp
        };
        let p_end = bi_size.checked_add(entries.checked_mul(4)?)?;
        if p_end > dib.len() {
            return None;
        }
        palette = dib[bi_size..p_end].to_vec();
        pix_off = p_end;
    }

    let stride = ((w as usize * bpp as usize + 31) / 32) * 4;
    if pix_off + stride * rows > dib.len() {
        return None;
    }
    let pix = &dib[pix_off..];
    let mut out = vec![0u8; (w as usize) * rows * 4];
    let mut alpha_nonzero = false;

    for row in 0..rows {
        let src_row = if top_down { row } else { rows - 1 - row };
        let src = &pix[src_row * stride..src_row * stride + stride];
        for x in 0..(w as usize) {
            let (r, g, b, a): (u8, u8, u8, u8) = match bpp {
                32 => {
                    let px = u32::from_le_bytes([
                        src[x * 4],
                        src[x * 4 + 1],
                        src[x * 4 + 2],
                        src[x * 4 + 3],
                    ]);
                    if comp == 3 || comp == 6 {
                        (
                            extract_mask(px, rmask),
                            extract_mask(px, gmask),
                            extract_mask(px, bmask),
                            if amask != 0 {
                                extract_mask(px, amask)
                            } else {
                                255
                            },
                        )
                    } else {
                        (src[x * 4 + 2], src[x * 4 + 1], src[x * 4], 255)
                    }
                }
                24 => (src[x * 3 + 2], src[x * 3 + 1], src[x * 3], 255),
                16 => {
                    let px16 = u16::from_le_bytes([src[x * 2], src[x * 2 + 1]]) as u32;
                    if comp == 3 {
                        (
                            extract_mask(px16, rmask),
                            extract_mask(px16, gmask),
                            extract_mask(px16, bmask),
                            if amask != 0 {
                                extract_mask(px16, amask)
                            } else {
                                255
                            },
                        )
                    } else {
                        // 5-5-5
                        let r = ((px16 >> 10) & 0x1F) as u8;
                        let g = ((px16 >> 5) & 0x1F) as u8;
                        let b = (px16 & 0x1F) as u8;
                        (
                            (r as u32 * 255 / 31) as u8,
                            (g as u32 * 255 / 31) as u8,
                            (b as u32 * 255 / 31) as u8,
                            255,
                        )
                    }
                }
                8 => {
                    let idx = src[x] as usize;
                    let p = palette.get(idx * 4..idx * 4 + 3)?;
                    (p[2], p[1], p[0], 255)
                }
                4 => {
                    let byte = src[x / 2];
                    let idx = if x % 2 == 0 { byte >> 4 } else { byte & 0x0F } as usize;
                    let p = palette.get(idx * 4..idx * 4 + 3)?;
                    (p[2], p[1], p[0], 255)
                }
                _ => return None,
            };
            if a != 0 {
                alpha_nonzero = true;
            }
            let di = ((row * w as usize) + x) * 4;
            out[di] = r;
            out[di + 1] = g;
            out[di + 2] = b;
            out[di + 3] = a;
        }
    }

    // 某些程序给出的 DIBV5 带 alpha 掩码但 alpha 全 0，按不透明处理
    if amask != 0 && !alpha_nonzero {
        for px in out.chunks_exact_mut(4) {
            px[3] = 255;
        }
    }
    Some((out, w, abs_h))
}

/// 生成 CF_DIBV5（BITMAPV5HEADER + 自下而上 BGRA，带 alpha 掩码）
pub fn rgba_to_dibv5(rgba: &[u8], w: u32, h: u32) -> Option<Vec<u8>> {
    if w == 0 || h == 0 || rgba.len() != (w as usize) * (h as usize) * 4 {
        return None;
    }
    let mut out = Vec::with_capacity(124 + rgba.len());
    out.extend(124u32.to_le_bytes()); // bV5Size
    out.extend((w as i32).to_le_bytes());
    out.extend((h as i32).to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(32u16.to_le_bytes());
    out.extend(3u32.to_le_bytes()); // BI_BITFIELDS
    out.extend(((w as u32) * (h as u32) * 4).to_le_bytes());
    out.extend(0i32.to_le_bytes());
    out.extend(0i32.to_le_bytes());
    out.extend(0u32.to_le_bytes());
    out.extend(0u32.to_le_bytes());
    out.extend(0x00FF_0000u32.to_le_bytes());
    out.extend(0x0000_FF00u32.to_le_bytes());
    out.extend(0x0000_00FFu32.to_le_bytes());
    out.extend(0xFF00_0000u32.to_le_bytes());
    out.extend(0x7352_4742u32.to_le_bytes()); // LCS_sRGB
    out.extend([0u8; 36]); // endpoints
    out.extend(0u32.to_le_bytes()); // gamma red
    out.extend(0u32.to_le_bytes()); // gamma green
    out.extend(0u32.to_le_bytes()); // gamma blue
    out.extend(4u32.to_le_bytes()); // LCS_GM_IMAGES
    out.extend(0u32.to_le_bytes()); // profile data
    out.extend(0u32.to_le_bytes()); // profile size
    out.extend(0u32.to_le_bytes()); // reserved
    for y in (0..h as usize).rev() {
        for x in 0..w as usize {
            let i = (y * w as usize + x) * 4;
            out.push(rgba[i + 2]);
            out.push(rgba[i + 1]);
            out.push(rgba[i]);
            out.push(rgba[i + 3]);
        }
    }
    Some(out)
}

/// 生成 24 位 CF_DIB（透明区域先与 bg 合成，供只认 CF_DIB 的旧程序使用）
pub fn rgba_to_dib24(rgba: &[u8], w: u32, h: u32, bg: [u8; 3]) -> Option<Vec<u8>> {
    if w == 0 || h == 0 || rgba.len() != (w as usize) * (h as usize) * 4 {
        return None;
    }
    let row_bytes = ((w as usize * 3 + 3) / 4) * 4;
    let mut out = Vec::with_capacity(40 + row_bytes * h as usize);
    out.extend(40u32.to_le_bytes());
    out.extend((w as i32).to_le_bytes());
    out.extend((h as i32).to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(24u16.to_le_bytes());
    out.extend(0u32.to_le_bytes()); // BI_RGB
    out.extend(0u32.to_le_bytes());
    out.extend(0i32.to_le_bytes());
    out.extend(0i32.to_le_bytes());
    out.extend(0u32.to_le_bytes());
    out.extend(0u32.to_le_bytes());
    for y in (0..h as usize).rev() {
        let mut row = vec![0u8; row_bytes];
        for x in 0..w as usize {
            let i = (y * w as usize + x) * 4;
            let a = rgba[i + 3] as u32;
            let inv = 255 - a;
            let r = ((rgba[i] as u32 * a + bg[0] as u32 * inv + 127) / 255) as u8;
            let g = ((rgba[i + 1] as u32 * a + bg[1] as u32 * inv + 127) / 255) as u8;
            let b = ((rgba[i + 2] as u32 * a + bg[2] as u32 * inv + 127) / 255) as u8;
            row[x * 3] = b;
            row[x * 3 + 1] = g;
            row[x * 3 + 2] = r;
        }
        out.extend_from_slice(&row);
    }
    Some(out)
}
