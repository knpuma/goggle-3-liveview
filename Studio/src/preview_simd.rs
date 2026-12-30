//! Half-resolution NV12 preview. Match nv12::rgb exactly, including values
//! outside studio range. Each group samples eight even luma columns.
use eframe::egui::Color32;
const WIDTH: usize = 960;
const HEIGHT: usize = 540;
const _: () = assert!(std::mem::size_of::<Color32>() == 4 && WIDTH % 8 == 0);

pub(crate) fn half(data: &[u8], pixels: &mut Vec<Color32>) {
    assert_eq!(data.len(), WIDTH * HEIGHT * 6);
    let (y, uv) = data.split_at(WIDTH * HEIGHT * 4);
    pixels.clear();
    pixels.reserve(WIDTH * HEIGHT);
    // SAFETY: ecolor 0.31 Color32 is repr(C) around [u8;4], in RGBA
    // order. Both kernels write 8 complete opaque pixels per iteration,
    // with unaligned stores allowed. Length is set only after every pixel
    // has been initialized. All input loads cover exactly 16 valid bytes.
    unsafe {
        let out = pixels.as_mut_ptr().cast::<u8>();
        for row in 0..HEIGHT {
            let y = y.as_ptr().add(row * WIDTH * 4);
            let uv = uv.as_ptr().add(row * WIDTH * 2);
            let dest = out.add(row * WIDTH * 4);
            for x in (0..WIDTH).step_by(8) {
                block(y.add(x * 2), uv.add(x * 2), dest.add(x * 4));
            }
        }
        pixels.set_len(WIDTH * HEIGHT);
    }
}

#[cfg(target_arch = "x86_64")]
#[inline(always)]
unsafe fn block(y: *const u8, uv: *const u8, dst: *mut u8) {
    use std::arch::x86_64::*;
    // SSE2 is baseline on x86-64. Signed pairwise products accumulate in
    // 32 bits to keep over-range colors from wrapping before saturation.
    unsafe {
        let mask = _mm_set1_epi16(255);
        let y = _mm_sub_epi16(
            _mm_and_si128(_mm_loadu_si128(y.cast()), mask),
            _mm_set1_epi16(16),
        );
        let uv = _mm_loadu_si128(uv.cast());
        let u = _mm_sub_epi16(_mm_and_si128(uv, mask), _mm_set1_epi16(128));
        let v = _mm_sub_epi16(_mm_srli_epi16::<8>(uv), _mm_set1_epi16(128));
        let mul = |a: i32, b: i32| _mm_set1_epi32((a & 65535) | (b << 16));
        let round = |n| _mm_srai_epi32::<8>(_mm_add_epi32(n, _mm_set1_epi32(128)));
        let convert = |yv, yu, uv| {
            let r = round(_mm_madd_epi16(yv, mul(298, 459)));
            let b = round(_mm_madd_epi16(yu, mul(298, 541)));
            let g = round(_mm_add_epi32(
                _mm_madd_epi16(yu, mul(298, 0)),
                _mm_madd_epi16(uv, mul(-55, -136)),
            ));
            (r, g, b)
        };
        let (r, g, b) = convert(
            _mm_unpacklo_epi16(y, v),
            _mm_unpacklo_epi16(y, u),
            _mm_unpacklo_epi16(u, v),
        );
        let (rr, gg, bb) = convert(
            _mm_unpackhi_epi16(y, v),
            _mm_unpackhi_epi16(y, u),
            _mm_unpackhi_epi16(u, v),
        );
        let rg = _mm_packus_epi16(_mm_packs_epi32(r, rr), _mm_packs_epi32(g, gg));
        let rg = _mm_unpacklo_epi8(rg, _mm_srli_si128::<8>(rg));
        let blue = _mm_packs_epi32(b, bb);
        let ba = _mm_unpacklo_epi8(_mm_packus_epi16(blue, blue), _mm_set1_epi8(-1));
        _mm_storeu_si128(dst.cast(), _mm_unpacklo_epi16(rg, ba));
        _mm_storeu_si128(dst.add(16).cast(), _mm_unpackhi_epi16(rg, ba));
    }
}

#[cfg(target_arch = "aarch64")]
#[inline(always)]
unsafe fn block(y: *const u8, uv: *const u8, dst: *mut u8) {
    use std::arch::aarch64::*;
    // Advanced SIMD is baseline on Windows ARM64 and Apple Silicon.
    unsafe {
        let widen = |p, offset| vsubq_s16(vreinterpretq_s16_u16(vmovl_u8(p)), vdupq_n_s16(offset));
        let y = widen(vld2_u8(y).0, 16);
        let uv = vld2_u8(uv);
        let u = widen(uv.0, 128);
        let v = widen(uv.1, 128);
        let convert = |y, u, v| {
            let l = vmlal_n_s16(vdupq_n_s32(128), y, 298);
            let r = vqshrun_n_s32::<8>(vmlal_n_s16(l, v, 459));
            let g = vqshrun_n_s32::<8>(vmlal_n_s16(vmlal_n_s16(l, u, -55), v, -136));
            let b = vqshrun_n_s32::<8>(vmlal_n_s16(l, u, 541));
            (r, g, b)
        };
        let (r, g, b) = convert(vget_low_s16(y), vget_low_s16(u), vget_low_s16(v));
        let (rr, gg, bb) = convert(vget_high_s16(y), vget_high_s16(u), vget_high_s16(v));
        let narrow = |lo, hi| vqmovn_u16(vcombine_u16(lo, hi));
        vst4_u8(
            dst,
            uint8x8x4_t(narrow(r, rr), narrow(g, gg), narrow(b, bb), vdup_n_u8(255)),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::nv12;
    #[test]
    fn exact_bt709_preview_and_reuse() {
        // Include unaligned input, extremes, clipping thresholds, non-neutral
        // chroma, and distinct values in all the skipped columns and rows.
        let mut bytes = vec![0u8; nv12::SIZE + 1];
        let data = &mut bytes[1..];
        let mut state = 0x9b8431e5u32;
        for value in data.iter_mut() {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            *value = state as u8;
        }
        let edge = [
            0, 1, 15, 16, 17, 127, 128, 129, 234, 235, 236, 240, 254, 255,
        ];
        for i in 0..edge.len().pow(3) {
            let j = 2 * (i % WIDTH) + 4 * WIDTH * (i / WIDTH);
            data[j] = edge[i % edge.len()];
            data[4 * WIDTH * HEIGHT + i * 2] = edge[i / edge.len() % edge.len()];
            data[4 * WIDTH * HEIGHT + i * 2 + 1] = edge[i / edge.len().pow(2)];
        }
        let mut dest = Vec::with_capacity(WIDTH * HEIGHT);
        let storage = dest.as_ptr();
        half(data, &mut dest);
        assert_eq!(dest.len(), WIDTH * HEIGHT);
        for (i, pixel) in dest.iter().enumerate() {
            let y = data[2 * (i % WIDTH) + 4 * WIDTH * (i / WIDTH)];
            let c = 4 * WIDTH * HEIGHT + 2 * i;
            let [r, g, b] = nv12::rgb(y, data[c], data[c + 1]);
            assert_eq!(*pixel, Color32::from_rgb(r, g, b), "pixel {i}");
        }
        data.fill(128);
        half(data, &mut dest);
        assert_eq!(storage, dest.as_ptr());
        assert_eq!(dest.len(), WIDTH * HEIGHT);
        assert!(dest.iter().all(|p| *p == Color32::from_rgb(130, 130, 130)));
    }
}
