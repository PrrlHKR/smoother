//! Where the islands go: side by side in a row, in the middle of the screen unless told otherwise.

use crate::config::Align;
use crate::{rect, Rect};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Item<K> {
    pub kind: K,
    pub w: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed<K> {
    pub kind: K,
    pub x: f32,
    pub w: f32,
}

/// A row of islands, centred as a whole.
pub fn row<K: Copy>(items: &[Item<K>], width: f32, gap: f32) -> Vec<Placed<K>> {
    let total = items.iter().map(|i| i.w + gap).sum::<f32>() - gap;
    let mut x = ((width - total) / 2.0).round();
    let mut out = Vec::with_capacity(items.len());
    for i in items {
        out.push(Placed { kind: i.kind, x, w: i.w });
        x += i.w + gap;
    }
    out
}

/// A row of islands on a bar of that width. The first or the last of them may stand in its `corners`,
/// apart from the others, which then go where `align` says in the room that is left.
pub fn arrange<K: Copy>(items: &[Item<K>], width: f32, gap: f32, margin: f32, align: Align, corners: (bool, bool)) -> Vec<Placed<K>> {
    let mut out = row(items, width, gap);
    let free = width - 2.0 * margin - (items.iter().map(|i| i.w + gap).sum::<f32>() - gap);
    if free < 0.0 || items.is_empty() {
        return out;
    }
    let n = out.len();
    if align == Align::Spread && n > 1 {
        let more = free / (n - 1) as f32;
        let mut x = margin;
        for p in &mut out {
            p.x = x.floor();
            x += p.w + gap + more;
        }
        return out;
    }
    let (a, b) = (corners.0 as usize, n - corners.1 as usize);
    let (mut from, mut to) = (margin, width - margin);
    if a == 1 {
        out[0].x = margin;
        from += out[0].w + gap;
    }
    if b < n && b >= a {
        out[b].x = (to - out[b].w).floor();
        to = out[b].x - gap;
    }
    if a >= b {
        return out;
    }
    let w = out[a..b].iter().map(|p| p.w + gap).sum::<f32>() - gap;
    let last = (to - w).floor().max(from);
    let mut x = match align {
        Align::Left => from,
        Align::Right => last,
        _ => ((width - w) / 2.0).round().clamp(from, last),
    };
    for p in &mut out[a..b] {
        p.x = x;
        x += p.w + gap;
    }
    out
}

/// Three groups on one edge: at both ends, and in the middle of the screen as far as those leave room for it.
pub fn groups<K: Copy>(items: &[(Item<K>, Align)], width: f32, gap: f32, margin: f32) -> Vec<Placed<K>> {
    let of = |a: Align| items.iter().filter(|i| i.1 == a).map(|i| i.0).collect::<Vec<_>>();
    let (left, mid, right) = (of(Align::Left), items.iter().filter(|i| !matches!(i.1, Align::Left | Align::Right)).map(|i| i.0).collect::<Vec<_>>(), of(Align::Right));
    let long = |v: &[Item<K>]| v.iter().map(|i| i.w + gap).sum::<f32>();
    if long(&left) + long(&mid) + long(&right) - gap > width - 2.0 * margin {
        return row(&[left, mid, right].concat(), width, gap);
    }
    let mut out = Vec::with_capacity(items.len());
    let mut put = |v: &[Item<K>], mut x: f32| {
        for i in v {
            out.push(Placed { kind: i.kind, x, w: i.w });
            x += i.w + gap;
        }
    };
    let end = (width - margin + gap - long(&right)).floor();
    let from = margin + long(&left);
    put(&left, margin);
    put(&mid, ((width - long(&mid) + gap) / 2.0).round().clamp(from, (end - long(&mid)).max(from)));
    put(&right, end);
    out
}

/// One island of a row takes a different width and the others make room for it. `hold` says which
/// point of it stays where it was: 0 is the left edge, 1 the right one. Who stood apart only moves when
/// it has to, and who no longer fits is left out.
pub fn grow<K: Copy + PartialEq>(row: &[Placed<K>], who: K, w: f32, hold: f32, width: f32, gap: f32, margin: f32) -> Vec<Placed<K>> {
    let Some(at) = row.iter().position(|p| p.kind == who) else { return row.to_vec() };
    let (old, last) = (row[at], (width - margin - w).max(margin));
    let new = Placed { x: (old.x + (old.w - w) * hold).round().clamp(margin, last), w, ..old };
    let mut out = vec![new];
    // Side by side, give or take what rounding does.
    let apart = |a: &Placed<K>, b: &Placed<K>| b.x - a.x - a.w > gap + 1.0;
    let mut x = new.x;
    for (i, p) in row[..at].iter().enumerate().rev() {
        x -= gap + p.w;
        if apart(p, &row[i + 1]) {
            x = x.min(p.x);
        }
        if x < margin {
            break;
        }
        out.insert(0, Placed { x, ..*p });
    }
    let mut x = new.x + new.w + gap;
    for (p, before) in row[at + 1..].iter().zip(&row[at..]) {
        if apart(before, p) {
            x = x.max(p.x);
        }
        if x + p.w > width - margin {
            break;
        }
        out.push(Placed { x, ..*p });
        x += p.w + gap;
    }
    out
}

/// How many apps fit. With overflow one slot goes to the "more" button.
pub fn fit_apps(count: usize, slot: f32, pad: f32, room: f32) -> usize {
    let slots = ((room - pad) / slot).floor().max(1.0) as usize;
    if count <= slots {
        count
    } else {
        slots.saturating_sub(1)
    }
}

/// Where a dragged thing belongs, given the centres of all things in order (its own included).
/// A neighbour gives way only once the pointer passes its centre.
pub fn drop_index(centres: &[f32], from: usize, x: f32) -> usize {
    let mut i = from;
    while i + 1 < centres.len() && x > centres[i + 1] {
        i += 1;
    }
    while i > 0 && x < centres[i - 1] {
        i -= 1;
    }
    i
}

pub fn move_item<T>(v: &mut Vec<T>, from: usize, to: usize) {
    if from != to && from < v.len() && to < v.len() {
        let x = v.remove(from);
        v.insert(to, x);
    }
}

/// Where a window of that size goes when it is dropped at a point: around it, but never over the
/// edges of `work`, and no larger than that.
pub fn land(size: (f32, f32), at: (f32, f32), work: Rect) -> Rect {
    let (w, h) = (size.0.min(work.w), size.1.min(work.h));
    let within = |v: f32, a: f32, b: f32| v.clamp(a, b.max(a)).round();
    rect(within(at.0 - w / 2.0, work.x, work.right() - w), within(at.1 - h / 2.0, work.y, work.bottom() - h), w, h)
}

/// Tight bounding box `(x, y, w, h)` covering `boxes`, clamped to `0..w` and `0..h`.
/// Empty input yields `(0, 0, 1, 1)` so an input window stays tiny and never spans the screen.
pub fn input_bounds(boxes: &[(i32, i32, i32, i32, i32)], w: i32, h: i32) -> (i32, i32, i32, i32) {
    let (mw, mh) = (w.max(0), h.max(0));
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    for &(l, t, r, b, _) in boxes {
        let (l, t, r, b) = (l.clamp(0, mw), t.clamp(0, mh), r.clamp(0, mw), b.clamp(0, mh));
        if r > l && b > t {
            min_x = min_x.min(l);
            min_y = min_y.min(t);
            max_x = max_x.max(r);
            max_y = max_y.max(b);
        }
    }
    if min_x < max_x && min_y < max_y {
        (min_x, min_y, max_x - min_x, max_y - min_y)
    } else {
        (0, 0, 1, 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn groups_keep_to_their_ends_and_out_of_each_other() {
        let i = |kind: u8, w: f32, a: Align| (Item { kind, w }, a);
        let at = |v: &[(Item<u8>, Align)]| groups(v, 1000.0, 10.0, 5.0).iter().map(|p| (p.kind, p.x)).collect::<Vec<_>>();
        assert_eq!(at(&[i(1, 100.0, Align::Right), i(2, 200.0, Align::Center), i(3, 50.0, Align::Left)]), [(3, 5.0), (2, 400.0), (1, 895.0)]);
        assert_eq!(at(&[i(1, 500.0, Align::Left), i(2, 200.0, Align::Center)]), [(1, 5.0), (2, 515.0)], "moves over for a long one");
        assert_eq!(at(&[i(2, 200.0, Align::Center), i(1, 500.0, Align::Right)]), [(2, 285.0), (1, 495.0)]);
        assert!(at(&[]).is_empty());
    }
    #[test]
    fn a_dropped_window_stays_on_its_screen() {
        let work = rect(-1920.0, 360.0, 1920.0, 1040.0);
        assert_eq!(land((800.0, 600.0), (-960.0, 880.0), work), rect(-1360.0, 580.0, 800.0, 600.0));
        assert_eq!(land((800.0, 600.0), (-1919.0, 361.0), work), rect(-1920.0, 360.0, 800.0, 600.0));
        assert_eq!(land((800.0, 600.0), (-1.0, 1399.0), work), rect(-800.0, 800.0, 800.0, 600.0));
        assert_eq!(land((2560.0, 1400.0), (-5.0, 900.0), work), work);
    }
    fn it(k: char, w: f32) -> Item<char> {
        Item { kind: k, w }
    }
    fn even(p: &[Placed<char>]) -> bool {
        p.windows(2).all(|w| (w[1].x - w[0].x - w[0].w - 8.0).abs() < 1e-3)
    }
    #[test]
    fn the_row_is_centred_whatever_is_in_it() {
        for items in [vec![it('p', 230.0)], vec![it('s', 232.0), it('p', 230.0), it('a', 346.0), it('i', 96.0)], vec![it('p', 200.0), it('a', 300.0)]] {
            let p = row(&items, 1920.0, 8.0);
            let last = p.last().unwrap();
            assert!(even(&p) && p.len() == items.len(), "{p:?}");
            assert!((p[0].x - (1920.0 - last.x - last.w)).abs() <= 1.0, "{p:?}");
        }
    }
    #[test]
    fn neighbours_step_back_from_the_one_that_grows() {
        let r = row(&[it('s', 200.0), it('p', 200.0), it('a', 300.0)], 1200.0, 8.0);
        let p = grow(&r, 'p', 400.0, 0.5, 1200.0, 8.0, 8.0);
        assert!(even(&p) && p.len() == 3);
        assert_eq!(p[1].x + 200.0, r[1].x + 100.0, "it stays over the same place");
        // The one at the end grows outwards and nobody has to move.
        let p = grow(&r, 's', 300.0, 1.0, 1200.0, 8.0, 8.0);
        assert_eq!((p[0].x + p[0].w, p[1], p[2]), (r[0].x + r[0].w, r[1], r[2]));
    }
    #[test]
    fn what_grows_stays_on_the_screen() {
        let r = row(&[it('w', 100.0), it('s', 200.0), it('p', 200.0), it('a', 300.0)], 1000.0, 8.0);
        let p = grow(&r, 's', 400.0, 1.0, 1000.0, 8.0, 8.0);
        assert_eq!(p[0], Placed { kind: 's', x: 8.0, w: 400.0 });
        assert!(even(&p) && p.last().unwrap().x + p.last().unwrap().w <= 992.0);
        assert_eq!(p.iter().map(|p| p.kind).collect::<String>(), "spa", "the outermost gives way");
    }
    #[test]
    fn the_row_goes_where_it_is_told() {
        let items = [it('s', 40.0), it('p', 200.0), it('a', 300.0), it('d', 40.0)];
        let xs = |align, corners| arrange(&items, 1200.0, 8.0, 8.0, align, corners).iter().map(|p| p.x).collect::<Vec<_>>();
        assert_eq!(xs(Align::Left, (false, false)), [8.0, 56.0, 264.0, 572.0]);
        assert_eq!(xs(Align::Right, (false, false)), [588.0, 636.0, 844.0, 1152.0]);
        assert_eq!(xs(Align::Center, (false, false)), [298.0, 346.0, 554.0, 862.0]);
        // The corners are taken first, and the middle stays the middle of the screen.
        assert_eq!(xs(Align::Center, (true, true)), [8.0, 346.0, 554.0, 1152.0]);
        assert_eq!(xs(Align::Left, (true, true)), [8.0, 56.0, 264.0, 1152.0]);
        assert_eq!(xs(Align::Right, (true, true)), [8.0, 636.0, 844.0, 1152.0]);
        // Spread out, corners make no difference.
        let v = arrange(&items, 1200.0, 8.0, 8.0, Align::Spread, (true, false));
        let gaps: Vec<f32> = v.windows(2).map(|w| w[1].x - w[0].x - w[0].w).collect();
        assert!((v[0].x, v[3].x + v[3].w) == (8.0, 1192.0) && gaps.iter().all(|g| (g - gaps[0]).abs() <= 1.0), "{v:?}");
    }
    #[test]
    fn a_full_row_keeps_clear_of_the_corners() {
        let items = [it('s', 40.0), it('p', 200.0), it('a', 300.0)];
        for align in Align::ALL {
            let v = arrange(&items, 572.0, 8.0, 8.0, *align, (true, false));
            assert!(even(&v) && v[0].x == 8.0, "{align:?} {v:?}");
            // Without room for all, it is one row again.
            assert_eq!(arrange(&items, 500.0, 8.0, 8.0, *align, (true, false)), row(&items, 500.0, 8.0));
        }
    }
    #[test]
    fn who_stands_apart_only_moves_when_it_has_to() {
        let r = arrange(&[it('s', 40.0), it('p', 200.0), it('a', 300.0)], 1200.0, 8.0, 8.0, Align::Spread, (true, false));
        let p = grow(&r, 'p', 400.0, 0.5, 1200.0, 8.0, 8.0);
        assert_eq!((p[0], p[2]), (r[0], r[2]));
        let p = grow(&r, 'p', 900.0, 0.5, 1200.0, 8.0, 8.0);
        assert_eq!(p.iter().map(|p| p.kind).collect::<String>(), "p", "no room beside it");
    }
    #[test]
    fn overflow_keeps_room_for_more() {
        assert_eq!(fit_apps(5, 40.0, 10.0, 210.0), 5);
        assert_eq!(fit_apps(6, 40.0, 10.0, 210.0), 4);
        assert_eq!(fit_apps(3, 40.0, 10.0, 0.0), 0);
    }
    #[test]
    fn neighbours_wait_for_the_pointer() {
        let c = [20.0, 60.0, 100.0, 140.0];
        assert_eq!(drop_index(&c, 1, 95.0), 1);
        assert_eq!(drop_index(&c, 1, 101.0), 2);
        assert_eq!(drop_index(&c, 1, 500.0), 3);
        assert_eq!(drop_index(&c, 3, 19.0), 0);
        let mut v = vec![1, 2, 3, 4];
        move_item(&mut v, 0, 2);
        assert_eq!(v, [2, 3, 1, 4]);
    }
    #[test]
    fn input_bounds_tightly_wraps_active_regions() {
        assert_eq!(input_bounds(&[], 1920, 1080), (0, 0, 1, 1));
        assert_eq!(input_bounds(&[(500, 500, 500, 520, 0), (-50, -50, -10, -10, 0)], 1920, 1080), (0, 0, 1, 1));
        let bar_and_panel = [(400, 1020, 1520, 1080, 20), (760, 420, 1160, 1020, 24)];
        let b = input_bounds(&bar_and_panel, 1920, 1080);
        assert_eq!(b, (400, 420, 1120, 660));
        assert!(b.2 < 1920 && b.3 < 1080);
        assert_eq!(input_bounds(&[(-40, 1030, 2000, 1120, 18)], 1920, 1080), (0, 1030, 1920, 50));
    }
}
