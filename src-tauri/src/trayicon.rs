//! Tray icon with a ring: how much of the tightest plan limit is used (green, amber from 80 %, red from 95 %).

use crate::limits::ToolLimits;

/// The highest use of any live window (not renewed, not paused) of the tools whose limits are on.
#[cfg(test)]
pub fn tightest_pct(limits: &[(String, ToolLimits)], off: &[String], now: i64) -> Option<f64> {
    limits
        .iter()
        .filter(|(id, _)| !off.contains(id))
        .flat_map(|(_, l)| l.windows.iter().flatten())
        .filter(|w| !w.paused && w.resets_at.is_none_or(|r| r > now))
        .map(|w| w.used_pct)
        .max_by(f64::total_cmp)
}

/// Tightest (short <=24h / 5h / daily, long >24h / weekly / monthly) live unpaused window percentages.
pub fn tightest_pair(limits: &[(String, ToolLimits)], off: &[String], now: i64) -> (Option<f64>, Option<f64>) {
    let mut short: Option<f64> = None;
    let mut long: Option<f64> = None;
    for (_, l) in limits.iter().filter(|(id, _)| !off.contains(id)) {
        for w in l.windows.iter().flatten().filter(|w| !w.paused && w.resets_at.is_none_or(|r| r > now)) {
            let is_long = w.kind == "weekly" || w.kind == "monthly" || w.hours.is_some_and(|h| h > 24.0);
            let slot = if is_long { &mut long } else { &mut short };
            *slot = Some(slot.map_or(w.used_pct, |p| p.max(w.used_pct)));
        }
    }
    (short, long)
}

fn color(pct: f64) -> [u8; 3] {
    if pct >= 95.0 {
        [0xE5, 0x48, 0x4D]
    } else if pct >= 80.0 {
        [0xE2, 0xA4, 0x3A]
    } else {
        [0x2B, 0xB3, 0x8A]
    }
}

/// `size`×`size` RGBA: the app icon (`base`, `bw`×`bh` RGBA) shrunk into the middle, a ring around it filled
/// clockwise from the top to `pct` %.
pub fn ring(base: &[u8], bw: u32, bh: u32, size: u32, pct: f64) -> Vec<u8> {
    let mut out = vec![0u8; (size * size * 4) as usize];
    let c = size as f64 / 2.0;
    let (outer, inner) = (c, c * 0.78);
    let fill = color(pct);
    let sweep = pct.clamp(0.0, 100.0) / 100.0 * std::f64::consts::TAU;
    // the icon, shrunk (nearest pixel) into the square that fits inside the ring
    let side = ((inner - 1.0) * std::f64::consts::SQRT_2).floor().max(1.0) as u32;
    let off = (size - side) / 2;
    for y in 0..size {
        for x in 0..size {
            let i = ((y * size + x) * 4) as usize;
            let (dx, dy) = (x as f64 + 0.5 - c, y as f64 + 0.5 - c);
            let d = (dx * dx + dy * dy).sqrt();
            if d <= outer && d >= inner {
                let angle = dx.atan2(-dy).rem_euclid(std::f64::consts::TAU); // 0 at the top, clockwise
                let px = if angle <= sweep { [fill[0], fill[1], fill[2], 255] } else { [0x80, 0x80, 0x80, 0x70] };
                out[i..i + 4].copy_from_slice(&px);
            } else if x >= off && x < off + side && y >= off && y < off + side && bw > 0 && bh > 0 {
                let sx = ((x - off) * bw / side).min(bw - 1);
                let sy = ((y - off) * bh / side).min(bh - 1);
                let j = ((sy * bw + sx) * 4) as usize;
                if j + 4 <= base.len() {
                    out[i..i + 4].copy_from_slice(&base[j..j + 4]);
                }
            }
        }
    }
    out
}

/// Draws concentric dual rings (outer = long weekly/monthly window, inner = short 5h/daily window) around the icon.
/// Falls back to the single `ring` when only one window is present, or the scaled base icon when neither is present.
pub fn dual_ring(base: &[u8], bw: u32, bh: u32, size: u32, short: Option<f64>, long: Option<f64>) -> Vec<u8> {
    match (short, long) {
        (Some(s), Some(l)) => {
            let mut out = vec![0u8; (size * size * 4) as usize];
            let c = size as f64 / 2.0;
            let (out_hi, out_lo) = (c, c * 0.87);
            let (in_hi, in_lo) = (c * 0.83, c * 0.71);
            let (s_fill, l_fill) = (color(s), color(l));
            let s_sweep = s.clamp(0.0, 100.0) / 100.0 * std::f64::consts::TAU;
            let l_sweep = l.clamp(0.0, 100.0) / 100.0 * std::f64::consts::TAU;
            let side = ((in_lo - 1.0) * std::f64::consts::SQRT_2).floor().max(1.0) as u32;
            let off = (size - side) / 2;
            for y in 0..size {
                for x in 0..size {
                    let i = ((y * size + x) * 4) as usize;
                    let (dx, dy) = (x as f64 + 0.5 - c, y as f64 + 0.5 - c);
                    let d = (dx * dx + dy * dy).sqrt();
                    let angle = dx.atan2(-dy).rem_euclid(std::f64::consts::TAU);
                    if d <= out_hi && d >= out_lo {
                        let px = if angle <= l_sweep { [l_fill[0], l_fill[1], l_fill[2], 255] } else { [0x80, 0x80, 0x80, 0x68] };
                        out[i..i + 4].copy_from_slice(&px);
                    } else if d <= in_hi && d >= in_lo {
                        let px = if angle <= s_sweep { [s_fill[0], s_fill[1], s_fill[2], 255] } else { [0x80, 0x80, 0x80, 0x68] };
                        out[i..i + 4].copy_from_slice(&px);
                    } else if x >= off && x < off + side && y >= off && y < off + side && bw > 0 && bh > 0 {
                        let sx = ((x - off) * bw / side).min(bw - 1);
                        let sy = ((y - off) * bh / side).min(bh - 1);
                        let j = ((sy * bw + sx) * 4) as usize;
                        if j + 4 <= base.len() {
                            out[i..i + 4].copy_from_slice(&base[j..j + 4]);
                        }
                    }
                }
            }
            out
        }
        (Some(p), None) | (None, Some(p)) => ring(base, bw, bh, size, p),
        (None, None) => base.to_vec(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::limits::Window;
    const NOW: i64 = 1_800_000_000_000;

    fn lim(status: &str, wins: &[(f64, i64, bool)]) -> ToolLimits {
        ToolLimits { status: status.into(), windows: Some(wins.iter().map(|(p, r, paused)| Window { kind: "5h".into(), used_pct: *p, resets_at: Some(*r), paused: *paused, ..Default::default() }).collect()), ..Default::default() }
    }

    #[test]
    fn tightest_skips_renewed_paused_and_switched_off() {
        let l = vec![
            ("claude".to_string(), lim("ok", &[(40.0, NOW + 1, false), (99.0, NOW - 1, false), (100.0, NOW + 1, true)])),
            ("codex".to_string(), lim("ok", &[(70.0, NOW + 1, false)])),
            ("gemini".to_string(), lim("ok", &[(90.0, NOW + 1, false)])),
        ];
        assert_eq!(tightest_pct(&l, &["gemini".into()], NOW), Some(70.0));
        assert_eq!(tightest_pct(&l, &[], NOW), Some(90.0));
        assert_eq!(tightest_pct(&[], &[], NOW), None);
        // last known numbers of an expired sign-in still count
        assert_eq!(tightest_pct(&[("claude".into(), lim("expired", &[(55.0, NOW + 1, false)]))], &[], NOW), Some(55.0));
    }

    fn px(img: &[u8], size: u32, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * size + x) * 4) as usize;
        [img[i], img[i + 1], img[i + 2], img[i + 3]]
    }

    #[test]
    fn ring_fills_clockwise_from_the_top() {
        let base = vec![255u8; 4 * 4 * 4]; // a white 4×4 icon
        let s = 32;
        let img = ring(&base, 4, 4, s, 50.0);
        assert_eq!(img.len(), (s * s * 4) as usize);
        let right = px(&img, s, s - 2, s / 2);
        let left = px(&img, s, 1, s / 2);
        assert_eq!(right, [0x2B, 0xB3, 0x8A, 255], "the right half is filled (green under 80 %)");
        assert!(left[3] > 0 && left[3] < 255 && left[..3] != right[..3], "the left half is the faint track");
        assert_eq!(px(&img, s, s / 2, s / 2), [255, 255, 255, 255], "the icon sits in the middle");
        assert_eq!(px(&img, s, 0, 0)[3], 0, "corners stay transparent");
        assert_eq!(px(&ring(&base, 4, 4, s, 96.0), s, 1, s / 2)[..3], [0xE5, 0x48, 0x4D], "red from 95 %");
        assert_eq!(px(&ring(&base, 4, 4, s, 85.0), s, s - 2, s / 2)[..3], [0xE2, 0xA4, 0x3A], "amber from 80 %");
    }

    #[test]
    fn dual_ring_draws_inner_5h_and_outer_weekly_arcs() {
        let l = vec![("claude".to_string(), ToolLimits {
            status: "ok".into(),
            windows: Some(vec![
                Window { kind: "5h".into(), hours: Some(5.0), used_pct: 96.0, resets_at: Some(NOW + 1), ..Default::default() },
                Window { kind: "weekly".into(), hours: Some(168.0), used_pct: 40.0, resets_at: Some(NOW + 1), ..Default::default() },
            ]),
            ..Default::default()
        })];
        assert_eq!(tightest_pair(&l, &[], NOW), (Some(96.0), Some(40.0)));
        let base = vec![255u8; 4 * 4 * 4];
        let s = 32;
        let img = dual_ring(&base, 4, 4, s, Some(96.0), Some(40.0));
        assert_eq!(img.len(), (s * s * 4) as usize);
        // outer ring on the right (90 deg = 25% <= 40%) is green (long window)
        assert_eq!(px(&img, s, s - 1, s / 2)[..3], [0x2B, 0xB3, 0x8A]);
        // inner ring on the left (270 deg = 75% <= 96%) is red (short 5h window)
        assert_eq!(px(&img, s, 4, s / 2)[..3], [0xE5, 0x48, 0x4D]);
        // outer ring on the left (75% > 40%) is track gray
        assert_eq!(px(&img, s, 0, s / 2)[..3], [0x80, 0x80, 0x80]);
    }
}
