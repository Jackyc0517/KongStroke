pub(crate) const LIFETIME_MS: u32 = 650;

pub(crate) fn placement(caret: [i32; 4], work: [i32; 4], dpi: i32) -> Option<[i32; 3]> {
    let [left, top, right, bottom] = caret.map(i64::from);
    let [wl, wt, wr, wb] = work.map(i64::from);
    let scale = |dip| (dip * i64::from(dpi.clamp(96, 768)) + 48) / 96;
    let size = scale(32);
    let gap = scale(9);
    if left < wl || left >= wr || right > wr || top < wt || bottom > wb
        || !(0..=size).contains(&(right - left)) || !(1..=2 * size).contains(&(bottom - top))
        || wr - wl < size
    {
        return None;
    }
    let x = (left - scale(5)).clamp(wl, wr - size);
    let y = if top - gap - size >= wt { top - gap - size }
        else if bottom + gap + size <= wb { bottom + gap }
        else { return None; };
    Some([x as i32, y as i32, size as i32])
}

pub(crate) fn opacity(elapsed_ms: u128, animated: bool) -> Option<u8> {
    if elapsed_ms >= u128::from(LIFETIME_MS) { return None; }
    if !animated { return Some(255); }
    let n = elapsed_ms as u32;
    let t = if n < 100 { n as f32 / 100. }
        else if n > 470 { (LIFETIME_MS - n) as f32 / 180. }
        else { 1. };
    Some((255. * t * t * (3. - 2. * t)).round() as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mode_hint_places_above_the_caret_at_dpi_and_uses_below_at_top_edge() {
        let work = [-100, -100, 300, 300];
        assert_eq!(placement([60, 30, 60, 50], work, 144), Some([52, -32, 48]));
        assert_eq!(placement([296, -98, 296, -78], work, 96), Some([268, -69, 32]));
    }

    #[test]
    fn mode_hint_skips_bad_or_off_monitor_caret_rectangles() {
        let work = [0, 0, 400, 300];
        for bad in [[0; 4], [10, 9, 10, 9], [12, 9, 11, 25], [420, 80, 421, 90], [120, -10, 121, 12]] {
            assert_eq!(placement(bad, work, 96), None, "{bad:?}");
        }
        assert_eq!(placement([10, 20, 10, 280], work, 96), None);
    }

    #[test]
    fn mode_hint_fades_only_when_enabled_and_expires_at_650_ms() {
        assert_eq!(opacity(0, false), Some(255));
        assert_eq!(opacity(649, false), Some(255));
        assert_eq!(opacity(650, false), None);
        assert!(opacity(10, true).unwrap() < 80);
        assert_eq!(opacity(150, true), Some(255));
        assert_eq!(opacity(470, true), Some(255));
        assert!(opacity(620, true).unwrap() < 80);
        assert_eq!(opacity(650, true), None);
    }
}
