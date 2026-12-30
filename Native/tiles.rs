// SPDX-License-Identifier: AGPL-3.0-only
#![no_std]

// One full-HD BGRA frame -> one quadrant of a full-HD mosaic.
// Preserve the original sampler on each platform. No heap, callbacks or worker threads.
const ROW: usize = 1920 * 4;
const HEIGHT: usize = 1080;

/// # Safety
/// The caller owns disjoint source and destination buffers of the supplied lengths
/// for this call. Neither pointer escapes. Stride and lengths are in bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fpv_tile(
    src: *const u8,
    src_len: usize,
    dst: *mut u8,
    dst_len: usize,
    stride: usize,
    slot: u32,
    average: u32,
) -> i32 {
    if src.is_null()
        || dst.is_null()
        || src_len != ROW * HEIGHT
        || slot >= 4
        || average > 1
        || stride < ROW
        || stride > (isize::MAX as usize) / HEIGHT
        || dst_len < stride * HEIGHT
    {
        return 0;
    }
    let origin = (slot as usize / 2) * (HEIGHT / 2) * stride + (slot as usize % 2) * (ROW / 2);
    // Each iteration reads at most two complete rows and writes exactly half a row.
    for y in 0..HEIGHT / 2 {
        unsafe {
            row(
                src.add(y * ROW * 2),
                dst.add(origin + y * stride),
                average != 0,
            )
        }
    }
    1
}

#[cfg(target_arch = "aarch64")]
#[inline]
unsafe fn row(src: *const u8, dst: *mut u8, average: bool) {
    use core::arch::aarch64::*;
    unsafe {
        for x in (0..ROW / 2).step_by(16) {
            let a = vld2q_u32(src.add(x * 2).cast());
            let mut out = vreinterpretq_u8_u32(a.0);
            if average {
                let b = vld2q_u32(src.add(ROW + x * 2).cast());
                let other = vreinterpretq_u8_u32(a.1);
                let left = vreinterpretq_u8_u32(b.0);
                let right = vreinterpretq_u8_u32(b.1);
                let lo = vaddq_u16(
                    vaddl_u8(vget_low_u8(out), vget_low_u8(other)),
                    vaddl_u8(vget_low_u8(left), vget_low_u8(right)),
                );
                let hi = vaddq_u16(vaddl_high_u8(out, other), vaddl_high_u8(left, right));
                out = vrshrn_high_n_u16::<2>(vrshrn_n_u16::<2>(lo), hi);
            }
            vst1q_u8(dst.add(x), out);
        }
    }
}

#[cfg(target_arch = "x86_64")]
#[inline]
unsafe fn row(src: *const u8, dst: *mut u8, average: bool) {
    use core::arch::x86_64::*;
    unsafe {
        // SSE2 is available on every x86-64 CPU. Pairwise sums fit in 16 bits.
        let sum = |p: *const u8| {
            let a = _mm_loadu_si128(p.cast());
            let b = _mm_loadu_si128(p.add(ROW).cast());
            let z = _mm_setzero_si128();
            let lo = _mm_add_epi16(_mm_unpacklo_epi8(a, z), _mm_unpacklo_epi8(b, z));
            let hi = _mm_add_epi16(_mm_unpackhi_epi8(a, z), _mm_unpackhi_epi8(b, z));
            let even = _mm_unpacklo_epi64(lo, hi);
            let odd = _mm_unpackhi_epi64(lo, hi);
            _mm_srli_epi16::<2>(_mm_add_epi16(_mm_add_epi16(even, odd), _mm_set1_epi16(2)))
        };
        for x in (0..ROW / 2).step_by(16) {
            let p = src.add(x * 2);
            let out = if average {
                _mm_packus_epi16(sum(p), sum(p.add(16)))
            } else {
                let a = _mm_shuffle_epi32::<0x88>(_mm_loadu_si128(p.cast()));
                let b = _mm_shuffle_epi32::<0x88>(_mm_loadu_si128(p.add(16).cast()));
                _mm_unpacklo_epi64(a, b)
            };
            _mm_storeu_si128(dst.add(x).cast(), out);
        }
    }
}

// A pair of input rows becomes one 960-wide row. This also lets the NV12
// writer use the exact same SIMD sampler without a full-frame scratch buffer.
#[allow(dead_code)]
pub fn half_row(source: &[u8], dest: &mut [u8]) {
    assert_eq!(source.len(), ROW * 2);
    assert_eq!(dest.len(), ROW / 2);
    unsafe { row(source.as_ptr(), dest.as_mut_ptr(), true) }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::vec;

    #[test]
    fn rejects_invalid_buffers_before_writing() {
        let src = vec![0; ROW * HEIGHT];
        let mut dst = vec![123; ROW * HEIGHT];
        for (input, output, stride, slot, filter) in [
            (src.len() - 1, dst.len(), ROW, 0, 0),
            (src.len(), dst.len() - 1, ROW, 0, 1),
            (src.len(), dst.len(), usize::MAX, 1, 0),
            (src.len(), dst.len(), ROW - 1, 1, 0),
            (src.len(), dst.len(), ROW, 4, 0),
            (src.len(), dst.len(), ROW, 0, 2),
        ] {
            assert_eq!(
                unsafe {
                    fpv_tile(
                        src.as_ptr(),
                        input,
                        dst.as_mut_ptr(),
                        output,
                        stride,
                        slot,
                        filter,
                    )
                },
                0
            );
        }
        assert!(dst.iter().all(|&x| x == 123));
    }

    #[test]
    fn both_filters_match_scalar_reference_with_padded_rows() {
        let mut src = vec![0; ROW * HEIGHT];
        for (i, x) in src.iter_mut().enumerate() {
            *x = ((i * 37) ^ (i >> 7) ^ (i >> 14)) as u8;
        }
        let stride = ROW + 64;
        let mut dst = vec![0; stride * HEIGHT];
        for mode in [0, 1] {
            for slot in 0..4 {
                dst.fill(117);
                assert_eq!(
                    unsafe {
                        fpv_tile(
                            src.as_ptr(),
                            src.len(),
                            dst.as_mut_ptr(),
                            dst.len(),
                            stride,
                            slot,
                            mode,
                        )
                    },
                    1
                );
                for (y, line) in dst.chunks_exact(stride).enumerate() {
                    for (x, &value) in line.iter().enumerate() {
                        let expected = if x / (ROW / 2) != slot as usize % 2
                            || y / (HEIGHT / 2) != slot as usize / 2
                        {
                            117
                        } else {
                            let i = (y * 2 % HEIGHT) * ROW + (x / 4 * 8 % ROW) + x % 4;
                            if mode == 0 {
                                src[i]
                            } else {
                                let sum = src[i] as u16
                                    + src[i + 4] as u16
                                    + src[i + ROW] as u16
                                    + src[i + ROW + 4] as u16;
                                ((sum + 2) / 4) as u8
                            }
                        };
                        assert_eq!(
                            value, expected,
                            "slot {slot}, mode {mode}, byte {x}, row {y}"
                        );
                    }
                }
            }
        }
    }
}
