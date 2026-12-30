//! Read only the SPS fields leading to progressive VUI timing. Input is
//! untrusted: all bit reads, shifts and syntax loops have fixed bounds.
struct Bits {
    data: Vec<u8>,
    pos: usize,
}

impl Bits {
    fn read(&mut self, n: usize) -> Option<u32> {
        let mut v = 0;
        for _ in 0..n {
            v = (v << 1) | u32::from((self.data.get(self.pos / 8)? >> (7 - self.pos % 8)) & 1);
            self.pos += 1;
        }
        Some(v)
    }
    fn flag(&mut self) -> Option<bool> {
        Some(self.read(1)? != 0)
    }
    fn ue(&mut self) -> Option<u32> {
        let mut n = 0;
        while !self.flag()? {
            n += 1;
            if n > 30 {
                return None;
            }
        }
        Some((1 << n) - 1 + self.read(n)?)
    }
    fn scaling_list(&mut self, count: usize) -> Option<()> {
        let mut scale = 8i64;
        for _ in 0..count {
            let code = i64::from(self.ue()?);
            let delta = if code % 2 == 0 {
                -code / 2
            } else {
                (code + 1) / 2
            };
            scale = (scale + delta).rem_euclid(256);
            if scale == 0 {
                break;
            }
        }
        Some(())
    }
}

fn sequence(sps: &[u8]) -> Option<(Bits, Option<(u16, u16)>)> {
    let (&header, payload) = sps.split_first()?;
    if header & 31 != 7 || payload.len() > 4096 {
        return None;
    }
    let mut b = Bits {
        data: Vec::with_capacity(payload.len()),
        pos: 0,
    };
    let mut zeros = 0;
    for &byte in payload {
        if byte == 3 && zeros == 2 {
            zeros = 0;
            continue;
        }
        b.data.push(byte);
        zeros = if byte == 0 { zeros + 1 } else { 0 };
    }
    let profile = b.read(8)?;
    let mut simple = matches!(profile, 66 | 77 | 100);
    b.read(16)?;
    b.ue()?;
    if matches!(
        profile,
        44 | 83 | 86 | 100 | 110 | 118 | 122 | 128 | 134 | 135 | 138 | 139 | 144 | 244
    ) {
        let chroma = b.ue()?;
        if chroma == 3 {
            b.flag()?;
        }
        let luma = b.ue()?;
        let color = b.ue()?;
        simple &= chroma == 1 && luma == 0 && color == 0;
        b.flag()?;
        if b.flag()? {
            for i in 0..if chroma == 3 { 12 } else { 8 } {
                if b.flag()? {
                    b.scaling_list(if i < 6 { 16 } else { 64 })?;
                }
            }
        }
    }
    b.ue()?;
    // POC type 2 has no B-picture presentation reordering. Other
    // configurations keep the general-purpose muxer.
    let order = b.ue()?;
    simple &= order == 2;
    match order {
        0 => {
            b.ue()?;
        }
        1 => {
            b.flag()?;
            b.ue()?;
            b.ue()?;
            let n = b.ue()?;
            if n > 255 {
                return None;
            }
            for _ in 0..n {
                b.ue()?;
            }
        }
        2 => {}
        _ => return None,
    }
    b.ue()?;
    b.flag()?;
    let width = b.ue()?.checked_add(1)?.checked_mul(16)?;
    let height = b.ue()?.checked_add(1)?.checked_mul(16)?;
    if !b.flag()? {
        return None;
    }
    b.flag()?;
    let mut crop = [0; 4];
    if b.flag()? {
        for edge in &mut crop {
            *edge = b.ue()?;
        }
    }
    let dimensions = if simple {
        let w = width.checked_sub((crop[0] + crop[1]).checked_mul(2)?)?;
        let h = height.checked_sub((crop[2] + crop[3]).checked_mul(2)?)?;
        (w > 0 && w <= 8192 && h > 0 && h <= 8192).then_some((w as u16, h as u16))
    } else {
        None
    };
    Some((b, dimensions))
}

pub(super) fn dimensions(sps: &[u8]) -> Option<(u16, u16)> {
    sequence(sps)?.1
}

pub(super) fn fps(sps: &[u8]) -> Option<f64> {
    let (mut b, _) = sequence(sps)?;
    if !b.flag()? {
        return None;
    }
    if b.flag()? && b.read(8)? == 255 {
        b.read(32)?;
    }
    if b.flag()? {
        b.flag()?;
    }
    if b.flag()? {
        b.read(4)?;
        if b.flag()? {
            b.read(24)?;
        }
    }
    if b.flag()? {
        b.ue()?;
        b.ue()?;
    }
    if !b.flag()? {
        return None;
    }
    let units = b.read(32)?;
    let scale = b.read(32)?;
    let hz = f64::from(scale) / (2. * f64::from(units));
    (5.0..=240.0).contains(&hz).then_some(hz)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_sps_parser() {
        let probe = include_bytes!("../media/probe.h264");
        let p = probe
            .windows(4)
            .position(|w| w[..3] == [0, 0, 1] && w[3] & 31 == 7)
            .unwrap()
            + 3;
        let sps = &probe[p..];
        assert_eq!(dimensions(sps), Some((1920, 1080)));
        let rate = fps(sps).unwrap();
        assert!((5.0..=240.0).contains(&rate));
        for n in 0..40 {
            let _ = fps(&sps[..n]);
        }
        assert!(fps(&[7; 4098]).is_none());
        assert!(fps(&[7, 100, 0, 42, 0, 0, 0, 0, 0, 0]).is_none());
    }
}
