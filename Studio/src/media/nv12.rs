//! Limited-range BT.709 RGB to NV12 for Media Foundation hardware encoders.
//! Average each 2x2 chroma block before rounding, retaining signed precision.
fn y(p: &[u8]) -> u8 {
    (16 + ((p[2] as i32 * 2991 + p[1] as i32 * 10064 + p[0] as i32 * 1016 + 8192) >> 14)) as u8
}
pub(super) fn convert<const WIDTH: usize>(src: &[u8], out: &mut [u8]) {
    let (luma, chroma) = out.split_at_mut(src.len() / 4);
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
