//! Limited-range BT.709 RGB to NV12 for both native encoders.
//! Average each 2x2 chroma block before rounding, retaining signed precision.
fn y(p: &[u8]) -> u8 {
    (16 + ((p[2] as i32 * 2991 + p[1] as i32 * 10064 + p[0] as i32 * 1016 + 8192) >> 14)) as u8
}
#[cfg(test)]
pub(super) fn convert<const WIDTH: usize>(src: &[u8], out: &mut [u8]) {
    let (luma, chroma) = out.split_at_mut(src.len() / 4);
    planes::<WIDTH>(src, luma, chroma)
}
pub(crate) fn planes<const WIDTH: usize>(src: &[u8], luma: &mut [u8], chroma: &mut [u8]) {
    for ((rows, yy), uv) in src
        .chunks_exact(WIDTH * 8)
        .zip(luma.chunks_exact_mut(WIDTH * 2))
        .zip(chroma.chunks_exact_mut(WIDTH))
    {
        for (v, pixel) in yy.iter_mut().zip(rows.chunks_exact(4)) {
            *v = y(pixel);
        }
        let (top, bottom) = rows.split_at(WIDTH * 4);
        for ((a, b), c) in top
            .chunks_exact(8)
            .zip(bottom.chunks_exact(8))
            .zip(uv.chunks_exact_mut(2))
        {
            let sum = |n: usize| {
                i32::from(a[n]) + i32::from(b[n]) + i32::from(a[n + 4]) + i32::from(b[n + 4])
            };
            let (r, g, b) = (sum(2), sum(1), sum(0));
            let bias = (128 << 16) + 32768;
            c[0] = ((bias - r * 1649 - g * 5547 + b * 7196) >> 16) as u8;
            c[1] = ((bias + r * 7196 - g * 6536 - b * 660) >> 16) as u8;
        }
    }
}
use super::{H, Video, W};
pub const SIZE: usize = W * H * 3 / 2;

// The decoder standardizes the matrix and range before emitting raw video.
// Generate only pixels the viewport or a snapshot actually needs.
#[inline]
pub fn rgb(y: u8, u: u8, v: u8) -> [u8; 3] {
    let light = (y as i32 - 16) * 298 + 128;
    let u = u as i32 - 128;
    let v = v as i32 - 128;
    let clip = |c: i32| ((c >> 8).clamp(0, 255)) as u8;
    [
        clip(light + 459 * v),
        clip(light - 55 * u - 136 * v),
        clip(light + 541 * u),
    ]
}
pub fn visit<const STEP: usize>(src: &[u8], mut pixel: impl FnMut([u8; 3])) {
    let (y, uv) = src.split_at(W * H);
    for (row, line) in y.chunks_exact(W).enumerate().step_by(STEP) {
        let c = &uv[row / 2 * W..(row / 2 + 1) * W];
        for (pair, chroma) in line.chunks_exact(2).zip(c.chunks_exact(2)) {
            pixel(rgb(pair[0], chroma[0], chroma[1]));
            if STEP == 1 {
                pixel(rgb(pair[1], chroma[0], chroma[1]));
            }
        }
    }
}
fn shrink<const STRIDE: usize>(src: &[u8], dst: &mut [u8]) {
    let (first, second) = src.split_at(W);
    for ((a, b), out) in first
        .chunks_exact(STRIDE * 2)
        .zip(second.chunks_exact(STRIDE * 2))
        .zip(dst.chunks_exact_mut(STRIDE))
    {
        for j in 0..STRIDE {
            out[j] = ((u16::from(a[j])
                + u16::from(a[j + STRIDE])
                + u16::from(b[j])
                + u16::from(b[j + STRIDE])
                + 2)
                >> 2) as u8;
        }
    }
}
// Compose each tile into the encoder's planes. The BGRA path needs just
// two half-width rows. NV12 averages luma and chroma independently.
pub(super) fn write(video: Video<'_>, y: &mut [u8], ys: usize, uv: &mut [u8], us: usize) {
    match video {
        Video::Single(src) if src.len() == SIZE => {
            let (luma, chroma) = src.split_at(W * H);
            for (dst, stride, source) in [(y, ys, luma), (uv, us, chroma)] {
                if stride == W {
                    dst.copy_from_slice(source)
                } else {
                    for (to, from) in dst.chunks_exact_mut(stride).zip(source.chunks_exact(W)) {
                        to[..W].copy_from_slice(from)
                    }
                }
            }
        }
        Video::Single(src) => {
            if ys == W && us == W {
                return planes::<W>(src, y, uv);
            }
            let mut rows = [0; W * 2];
            for (n, chunk) in src.chunks_exact(W * 8).enumerate() {
                planes::<W>(chunk, &mut rows, &mut uv[n * us..n * us + W]);
                y[2 * n * ys..2 * n * ys + W].copy_from_slice(&rows[..W]);
                y[(2 * n + 1) * ys..(2 * n + 1) * ys + W].copy_from_slice(&rows[W..]);
            }
        }
        Video::Grid(frames) => {
            const HALF: usize = W / 2;
            let mut scratch = [0u8; W * 4];
            let mut rows = [0; W];
            for (i, frame) in frames.iter().enumerate() {
                let x = i % 2 * HALF;
                for line in (0..H / 2).step_by(2) {
                    let row = i / 2 * (H / 2) + line;
                    let a = row * ys + x;
                    let b = row / 2 * us + x;
                    let dest = &mut uv[b..b + HALF];
                    match frame {
                        None => {
                            y[a..a + HALF].fill(16);
                            y[a + ys..a + ys + HALF].fill(16);
                            dest.fill(128);
                        }
                        Some(f) if f.pixels.len() == SIZE => {
                            let data = &f.pixels;
                            let start = line * 2 * W;
                            shrink::<1>(&data[start..start + 2 * W], &mut y[a..a + HALF]);
                            shrink::<1>(
                                &data[start + 2 * W..start + 4 * W],
                                &mut y[a + ys..a + ys + HALF],
                            );
                            let c = (H + line) * W;
                            shrink::<2>(&data[c..c + 2 * W], dest);
                        }
                        Some(f) => {
                            for (dy, part) in scratch.chunks_exact_mut(W * 2).enumerate() {
                                let offset = (line + dy) * W * 8;
                                crate::tiles::half_row(&f.pixels[offset..offset + W * 8], part);
                            }
                            planes::<HALF>(&scratch, &mut rows, dest);
                            y[a..a + HALF].copy_from_slice(&rows[..HALF]);
                            y[a + ys..a + ys + HALF].copy_from_slice(&rows[HALF..]);
                        }
                    }
                }
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn limited_range() {
        let mut frame = [0; 6];
        convert::<2>(&[0; 16], &mut frame);
        assert_eq!(frame, [16, 16, 16, 16, 128, 128]);
        convert::<2>(&[255; 16], &mut frame);
        assert_eq!(frame, [235, 235, 235, 235, 128, 128]);
        convert::<2>(&[0, 0, 255, 255].repeat(4), &mut frame);
        assert_eq!(frame, [63, 63, 63, 63, 102, 240]);
    }
}

#[cfg(test)]
mod mixed {
    use super::*;
    use crate::engine::Frame;
    use std::{sync::Arc, time::Instant};
    fn make(pixels: Vec<u8>) -> Option<Arc<Frame>> {
        Some(Arc::new(Frame {
            pixels,
            at: Instant::now(),
            number: 1,
            spare: Default::default(),
        }))
    }
    #[test]
    fn padded_mixed_mosaic_and_chroma() {
        let mut data = vec![235; SIZE];
        data[W * H..].fill(128);
        data[W * H..W * H + 4].copy_from_slice(&[80, 180, 120, 140]);
        let slots = [
            make(data),
            None,
            make([0, 0, 255, 255].repeat(W * H)),
            make([255, 255, 255, 255].repeat(W * H)),
        ];
        let (ys, us) = (W + 64, W + 32);
        let mut luma = vec![9; ys * H];
        let mut uv = vec![9; us * H / 2];
        write(Video::Grid(&slots), &mut luma, ys, &mut uv, us);
        assert_eq!(&uv[..2], &[114, 144]);
        for row in 0..H {
            let line = &luma[row * ys..(row + 1) * ys];
            let (left, right) = if row < H / 2 { (235, 16) } else { (63, 235) };
            assert!(line[..W / 2].iter().all(|&x| x == left));
            assert!(line[W / 2..W].iter().all(|&x| x == right));
            assert!(line[W..].iter().all(|&x| x == 9));
        }
        assert_eq!(&uv[H / 4 * us..H / 4 * us + 2], &[102, 240]);
        assert_eq!(&uv[W / 2..W / 2 + 2], &[128, 128]);
        assert!(
            uv.chunks_exact(us)
                .all(|row| row[W..].iter().all(|&x| x == 9))
        );
        assert_eq!(rgb(63, 102, 240), [255, 1, 0]);
    }
    #[test]
    fn single_nv12_keeps_native_samples_and_padding() {
        let frame: Vec<u8> = (0..SIZE).map(|x| x as u8).collect();
        let stride = W + 32;
        let mut dst = vec![4; stride * H * 3 / 2];
        let (y, uv) = dst.split_at_mut(stride * H);
        write(Video::Single(&frame), y, stride, uv, stride);
        for (src, out) in frame.chunks_exact(W).zip(dst.chunks_exact(stride)) {
            assert_eq!(src, &out[..W]);
            assert_eq!(&out[W..], &[4; 32]);
        }
    }
}
