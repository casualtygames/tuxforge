//! Decodes the game's BLP2 textures (spell icons) and re-encodes them as PNG
//! data URLs for the talent planner.
use super::*;

fn rgb565(c: u16) -> [u8; 3] {
    let (r, g, b) = ((c >> 11) & 31, (c >> 5) & 63, c & 31);
    [(r * 255 / 31) as u8, (g * 255 / 63) as u8, (b * 255 / 31) as u8]
}
/// Colors of one DXT block into `px` (4x4 RGBA). `four` forces the
/// four-color mode used by DXT3 and DXT5.
fn color_block(b: &[u8], px: &mut [[u8; 4]; 16], four: bool) {
    let c0 = u16::from_le_bytes([b[0], b[1]]);
    let c1 = u16::from_le_bytes([b[2], b[3]]);
    let (a, z) = (rgb565(c0), rgb565(c1));
    let mix = |p: u16, q: u16, d: u16| -> [u8; 3] {
        std::array::from_fn(|i| ((a[i] as u16 * p + z[i] as u16 * q) / d) as u8)
    };
    let palette: [[u8; 4]; 4] = if four || c0 > c1 {
        let (m, n) = (mix(2, 1, 3), mix(1, 2, 3));
        [[a[0], a[1], a[2], 255], [z[0], z[1], z[2], 255], [m[0], m[1], m[2], 255], [n[0], n[1], n[2], 255]]
    } else {
        let m = mix(1, 1, 2);
        [[a[0], a[1], a[2], 255], [z[0], z[1], z[2], 255], [m[0], m[1], m[2], 255], [0, 0, 0, 0]]
    };
    let bits = u32::from_le_bytes([b[4], b[5], b[6], b[7]]);
    for (i, p) in px.iter_mut().enumerate() {
        *p = palette[((bits >> (2 * i)) & 3) as usize];
    }
}
/// RGBA pixels of the largest mipmap.
pub fn decode(b: &[u8]) -> Result<(usize, usize, Vec<u8>)> {
    ensure!(b.get(..4) == Some(b"BLP2") && b.len() >= 1172, "Not a BLP2 texture");
    let (encoding, alpha_bits, format) = (b[8], b[9], b[10]);
    let w = le(b, 12)? as usize;
    let h = le(b, 16)? as usize;
    ensure!((1..=1024).contains(&w) && (1..=1024).contains(&h), "Unsupported texture size");
    let (offset, size) = (le(b, 20)? as usize, le(b, 84)? as usize);
    let data = b.get(offset..offset + size).context("Truncated texture")?;
    let mut out = vec![0u8; w * h * 4];
    match encoding {
        // Palettized, with separate alpha.
        1 => {
            let palette = &b[148..1172];
            let alpha = &data[(w * h).min(data.len())..];
            for i in 0..w * h {
                let c = *data.get(i).context("Truncated texture")? as usize * 4;
                let a = match alpha_bits {
                    0 => 255,
                    1 => ((alpha.get(i / 8).unwrap_or(&0) >> (i % 8)) & 1) * 255,
                    4 => ((alpha.get(i / 2).unwrap_or(&0) >> (4 * (i % 2))) & 15) * 17,
                    _ => *alpha.get(i).unwrap_or(&255),
                };
                out[4 * i..4 * i + 4].copy_from_slice(&[palette[c + 2], palette[c + 1], palette[c], a]);
            }
        }
        // DXT1 (format 0), DXT3 (1) or DXT5 (7).
        2 => {
            let block = if format == 0 { 8 } else { 16 };
            let (bw, bh) = (w.div_ceil(4), h.div_ceil(4));
            ensure!(data.len() >= bw * bh * block, "Truncated texture");
            for by in 0..bh {
                for bx in 0..bw {
                    let blk = &data[(by * bw + bx) * block..][..block];
                    let mut px = [[0u8; 4]; 16];
                    match format {
                        0 => color_block(blk, &mut px, false),
                        1 => {
                            color_block(&blk[8..], &mut px, true);
                            for (i, p) in px.iter_mut().enumerate() {
                                p[3] = ((blk[i / 2] >> (4 * (i % 2))) & 15) * 17;
                            }
                        }
                        _ => {
                            color_block(&blk[8..], &mut px, true);
                            let (a0, a1) = (blk[0] as u32, blk[1] as u32);
                            let idx = blk[2..8].iter().rev().fold(0u64, |v, x| (v << 8) | *x as u64);
                            for (i, p) in px.iter_mut().enumerate() {
                                let k = ((idx >> (3 * i)) & 7) as u32;
                                p[3] = match (k, a0 > a1) {
                                    (0, _) => a0,
                                    (1, _) => a1,
                                    (k, true) => ((8 - k) * a0 + (k - 1) * a1) / 7,
                                    (6, false) => 0,
                                    (7, false) => 255,
                                    (k, false) => ((6 - k) * a0 + (k - 1) * a1) / 5,
                                } as u8;
                            }
                        }
                    }
                    for (i, p) in px.iter().enumerate() {
                        let (x, y) = (bx * 4 + i % 4, by * 4 + i / 4);
                        if x < w && y < h {
                            out[4 * (y * w + x)..][..4].copy_from_slice(p);
                        }
                    }
                }
            }
        }
        // Uncompressed BGRA.
        3 => {
            ensure!(data.len() >= w * h * 4, "Truncated texture");
            for i in 0..w * h {
                let p = &data[4 * i..4 * i + 4];
                out[4 * i..4 * i + 4].copy_from_slice(&[p[2], p[1], p[0], p[3]]);
            }
        }
        _ => return Err(anyhow!("Unsupported texture encoding")),
    }
    Ok((w, h, out))
}
fn le(b: &[u8], at: usize) -> Result<u32> {
    Ok(u32::from_le_bytes(b.get(at..at + 4).context("Truncated texture")?.try_into()?))
}
pub fn png(w: usize, h: usize, rgba: &[u8]) -> Result<Vec<u8>> {
    fn chunk(out: &mut Vec<u8>, kind: &[u8], data: &[u8]) {
        out.extend((data.len() as u32).to_be_bytes());
        let mut crc = flate2::Crc::new();
        crc.update(kind);
        crc.update(data);
        out.extend(kind);
        out.extend(data);
        out.extend(crc.sum().to_be_bytes());
    }
    let mut raw = Vec::with_capacity((w * 4 + 1) * h);
    for row in rgba.chunks(w * 4) {
        raw.push(0);
        raw.extend(row);
    }
    let mut z = flate2::write::ZlibEncoder::new(vec![], flate2::Compression::default());
    z.write_all(&raw)?;
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut header = vec![];
    header.extend((w as u32).to_be_bytes());
    header.extend((h as u32).to_be_bytes());
    header.extend([8, 6, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &header);
    chunk(&mut out, b"IDAT", &z.finish()?);
    chunk(&mut out, b"IEND", &[]);
    Ok(out)
}
pub fn data_url(png: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::from("data:image/png;base64,");
    for c in png.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= c.len() {
                s.push(A[(n >> (18 - 6 * i)) as usize & 63] as char);
            } else {
                s.push('=');
            }
        }
    }
    s
}

#[test]
fn dxt1_and_png() -> Result<()> {
    // A 4x4 DXT1 texture: white (c0) and black (c1), all pixels index 0.
    let mut b = vec![0u8; 1172];
    b[..4].copy_from_slice(b"BLP2");
    b[4] = 1;
    b[8] = 2;
    b[12] = 4;
    b[16] = 4;
    b[20..24].copy_from_slice(&1172u32.to_le_bytes());
    b[84..88].copy_from_slice(&8u32.to_le_bytes());
    b.extend([0xFF, 0xFF, 0, 0, 0, 0, 0, 0]);
    let (w, h, px) = decode(&b)?;
    assert_eq!((w, h, &px[..4]), (4, 4, &[255, 255, 255, 255][..]));
    let p = png(w, h, &px)?;
    assert_eq!(&p[1..4], b"PNG");
    assert!(data_url(&p).starts_with("data:image/png;base64,iVBORw0KGgo"));
    Ok(())
}
