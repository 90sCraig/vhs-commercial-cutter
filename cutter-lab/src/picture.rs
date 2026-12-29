//! 2 Hz features on the same cropped luma plane as the primary scan. No images persisted.
use std::io::Read;
pub fn sample(mut stream: impl Read) -> Result<Vec<[u64; 10]>, String> {
    let mut out = Vec::new();
    let mut f = [0u8; 84 * 64];
    loop {
        if stream.read(&mut f[..1]).map_err(|e| e.to_string())? == 0 {
            break;
        }
        stream.read_exact(&mut f[1..]).map_err(|e| e.to_string())?;
        let mut row = [0u64; 10];
        for (i, (x, y)) in [(2, 2), (62, 2), (2, 46), (62, 46)].into_iter().enumerate() {
            // Quantize strong oriented edges into an 8x8 corner mask. Persistence across shots matters, not one frame.
            for a in 0..64 {
                let u = x + a % 8 * 2 + (y + a / 8 * 2) * 84;
                let dx = f[u].abs_diff(f[u + 2]);
                let dy = f[u].abs_diff(f[u + 168]);
                if dx.max(dy) > 36 {
                    row[i] |= 1 << a
                }
            }
        }
        for j in 0..14 {
            for k in 0..4 {
                if row[4 + k] != j as u64 {
                    continue;
                }
                let (n, o, d) = match k {
                    0 => (76, j * 84 + 4, 1),
                    1 => (76, (63 - j) * 84 + 4, 1),
                    2 => (56, 336 + j, 84),
                    _ => (56, 336 + 83 - j, 84),
                };
                if (0..n).filter(|i| f[o + i * d] < 37).count() * 10 >= n * 9 {
                    row[4 + k] += 1
                }
            }
        }
        for y in 0..8 {
            for x in 0..8 {
                let mut sum = 0;
                for j in 0..8 {
                    for i in 0..10 {
                        sum += f[(y * 8 + j) * 84 + 2 + x * 10 + i] as u64
                    }
                }
                let m = sum / 80;
                row[8 + (y / 4)] |= (m / 64) << ((y % 4) * 16 + x * 2);
            }
        }
        out.push(row);
    }
    Ok(out)
}
