//! Where the islands of one screen go.
use crate::state::State;
use crate::ui::Ctx;
use crate::views::bar;
use smooth_compose::painter::Shared;
use smooth_core::config::{Align, Dock, Edge, Island};
use smooth_core::layout::{arrange, fit_apps, groups, grow, Item, Placed};
use smooth_core::{rect, Rect};
use std::cmp::Ordering;

pub const GAP: f32 = 8.0;
pub const MARGIN: f32 = 8.0;
/// The strip kept free for what is at that edge of a screen; 0 when nothing is.
pub fn strip(st: &State, monitor: isize, edge: Edge) -> f32 {
    if !st.cfg.bar.uses(edge, st.screen_name(monitor)) {
        return 0.0;
    }
    bar::PILL_H.max(if st.cfg.bar.edge_of(Island::Apps) == edge { bar::apps_h(st) } else { 0.0 }) + MARGIN * 2.0 - 4.0
}
/// Between the strips, or the edges of the screen: `(top, bottom)`.
fn free(st: &State, ctx: Ctx) -> (f32, f32) {
    let of = |e| strip(st, ctx.monitor, e).max(MARGIN);
    (of(Edge::Top), ctx.h - of(Edge::Bottom))
}
/// How far what floats stays away from an edge. The whole row is kept clear, even when a notification makes the pill taller.
fn inset(st: &State, edge: Edge) -> f32 {
    let gap = match bar::dock(st) {
        _ if !st.cfg.bar.magnify || st.cfg.bar.edge_of(Island::Apps) != edge => 10.0,
        Dock::Island => 16.0,
        // Its icons rise higher.
        _ => bar::reach(st),
    };
    let of = |i: Island, h: f32| if st.cfg.bar.edge_of(i) == edge { h } else { 0.0 };
    MARGIN + of(Island::Pill, bar::pill_height(st)).max(of(Island::Apps, bar::apps_h(st))).max(bar::H) + gap
}
/// The edge something belongs to that opens from there.
pub fn side(st: &State, ctx: Ctx, from: Rect) -> Edge {
    match st.cfg.bar.split() {
        true if from.cy() > ctx.h / 2.0 => Edge::Bottom,
        true => Edge::Top,
        false => st.cfg.bar.edge,
    }
}
/// The edge an open popover belongs to.
pub fn nearest(st: &State, ctx: Ctx, r: Rect) -> Edge {
    match st.cfg.bar.split() {
        true if (ctx.h - r.bottom() - inset(st, Edge::Bottom)).abs() <= (r.y - inset(st, Edge::Top)).abs() => Edge::Bottom,
        true => Edge::Top,
        false => st.cfg.bar.edge,
    }
}

/// Places in units of the interface, on a screen of `w`×`h` such units. Fills in `ctx.apps`.
/// `grown`: an island that has turned into a panel of that size; the others make room for it.
pub fn islands(st: &State, sh: &Shared, ctx: &mut Ctx, grown: Option<(Island, (f32, f32))>) -> Vec<(Island, Rect)> {
    if !st.cfg.bar.split() {
        return line(st, sh, ctx, grown, st.cfg.bar.edge);
    }
    let mut out = line(st, sh, ctx, grown, Edge::Bottom);
    out.extend(line(st, sh, ctx, grown, Edge::Top));
    out
}
/// What is at one edge.
fn line(st: &State, sh: &Shared, ctx: &mut Ctx, grown: Option<(Island, (f32, f32))>, edge: Edge) -> Vec<(Island, Rect)> {
    let (split, order) = (st.cfg.bar.split(), &st.cfg.bar.order);
    let mid = order.iter().position(|i| *i == Island::Pill).unwrap_or(0);
    let screen = st.screen_name(ctx.monitor);
    let mut items: Vec<_> = order
        .iter()
        .filter(|i| st.cfg.bar.edge_of(**i) == edge && st.cfg.bar.shows(**i, screen))
        .map(|i| Item { kind: *i, w: if *i == Island::Apps { 0.0 } else { bar::size(st, sh, *ctx, *i).0 } })
        .collect();
    // Keep the user's position in the order even when all favourite apps are closed.
    items.retain(|i| i.kind != Island::Tray || i.w > 0.0);
    // The apps take what the others leave.
    let here = items.iter().any(|i| i.kind == Island::Apps);
    let n = if here { st.tasks_on(ctx.monitor).len() } else { 0 };
    items.retain(|i| i.kind != Island::Apps || n > 0);
    loop {
        let others: f32 = items.iter().filter(|i| i.kind != Island::Apps).map(|i| i.w + GAP).sum();
        let (least, room) = (if n > 0 { bar::pad(st) * 2.0 + bar::slot(st) } else { -GAP }, ctx.w - MARGIN * 2.0 - others);
        let fit = fit_apps(n, bar::slot(st), bar::pad(st) * 2.0, room);
        if here {
            ctx.apps = fit;
        }
        if fit >= n.min(4) && room >= least {
            break;
        }
        // Too tight: apps matter more than the widgets, and those furthest from the pill go first.
        let far = |i: &Item<Island>| order.iter().position(|o| *o == i.kind).unwrap_or(mid).abs_diff(mid);
        let Some(out) = items.iter().filter(|i| !i.kind.fixed()).max_by_key(|i| far(i)).map(|i| i.kind) else { break };
        items.retain(|i| i.kind != out);
    }
    for i in items.iter_mut().filter(|i| i.kind == Island::Apps) {
        i.w = bar::size(st, sh, *ctx, Island::Apps).0;
    }
    // At the ends of the row, Start and the button for the desktop go to the corners, where Windows has them.
    let align = st.cfg.bar.align;
    let corners = (items.first().is_some_and(|i| i.kind == Island::Start), items.last().is_some_and(|i| i.kind == Island::ShowDesktop));
    let mut placed = if split { groups(&items.iter().map(|i| (*i, st.cfg.bar.along(i.kind))).collect::<Vec<_>>(), ctx.w, GAP, MARGIN) } else { arrange(&items, ctx.w, GAP, MARGIN, align, corners) };
    if let Some((i, s)) = grown {
        // A panel stays over its island, and one from the side opens away from the pill. A row that begins at one side
        // of the screen has no room there, so it opens towards the other.
        let at = order.iter().position(|o| *o == i).unwrap_or(mid);
        let hold = match (if split { st.cfg.bar.along(i) } else { align }, at.cmp(&mid)) {
            _ if split && st.cfg.bar.along(i) == Align::Center => 0.5,
            (Align::Left, _) => 0.0,
            (Align::Right, _) => 1.0,
            (_, Ordering::Less) => 1.0,
            (_, Ordering::Equal) => 0.5,
            (_, Ordering::Greater) => 0.0,
        };
        placed = grow(&placed, i, s.0, hold, ctx.w, GAP, MARGIN);
    }
    let bottom = edge == Edge::Bottom;
    let line = if bottom { ctx.h - MARGIN - bar::PILL_H / 2.0 } else { MARGIN + bar::PILL_H / 2.0 };
    let place = |p: Placed<Island>| {
        let dock = if p.kind == Island::Apps { bar::dock(st) } else { Dock::Island };
        let rest = if p.kind == Island::Pill || dock != Dock::Island { bar::PILL_H } else { bar::H };
        // The shelf stands on the edge of the screen.
        let down = if dock == Dock::Shelf && grown.is_none_or(|g| g.0 != p.kind) { MARGIN } else { 0.0 };
        let h = match grown {
            Some((i, s)) if i == p.kind => s.1,
            _ if p.kind == Island::Pill => bar::pill_height(st),
            _ if p.kind == Island::Apps => bar::apps_h(st),
            _ => bar::H,
        };
        // Panels grow away from the edge.
        (p.kind, rect(p.x, if bottom { line + rest / 2.0 - h + down } else { line - rest / 2.0 }, p.w, h))
    };
    placed.into_iter().map(place).collect()
}

/// A panel over the row, or below one at the top.
pub fn popover(st: &State, ctx: Ctx, from: Rect, size: (f32, f32)) -> Rect {
    let edge = side(st, ctx, from);
    let (inset, (top, bottom)) = (inset(st, edge), free(st, ctx));
    // The row at the other edge keeps some distance too.
    let far = if edge == Edge::Bottom { top } else { ctx.h - bottom } + if st.cfg.bar.split() { GAP } else { 0.0 };
    let w = size.0.min((ctx.w - 2.0 * MARGIN).max(1.0));
    let h = size.1.min((ctx.h - inset - far).max(1.0));
    let x = (from.cx() - w / 2.0).clamp(MARGIN, (ctx.w - w - MARGIN).max(MARGIN));
    let y = if edge == Edge::Bottom { ctx.h - inset - h } else { inset };
    rect(x, y, w, h)
}

/// A panel of size `s` that floats next to `from`, away from the edge.
pub fn above(st: &State, ctx: Ctx, from: Rect, s: (f32, f32), gap: f32) -> Rect {
    let x = (from.cx() - s.0 / 2.0).clamp(MARGIN, (ctx.w - s.0 - MARGIN).max(MARGIN));
    let bottom = ctx.h - MARGIN - bar::PILL_H;
    let y = if side(st, ctx, from) == Edge::Bottom { from.y.min(bottom + 3.0) - gap - s.1 } else { from.bottom().max(MARGIN + bar::PILL_H - 3.0) + gap };
    rect(x, y.clamp(MARGIN, (ctx.h - s.1 - MARGIN).max(MARGIN)), s.0, s.1)
}
/// A folder that opens to the side: `from` is as wide as what it opens from, and as high as its line there.
pub fn aside(st: &State, ctx: Ctx, from: Rect, s: (f32, f32)) -> Rect {
    let right = from.right() - 4.0;
    let x = if right + s.0 > ctx.w - MARGIN { from.x + 4.0 - s.0 } else { right };
    let (top, bottom) = free(st, ctx);
    rect(x.clamp(MARGIN, (ctx.w - s.0 - MARGIN).max(MARGIN)), (from.y - 8.0).clamp(top, (bottom - s.1).max(top)), s.0, s.1)
}
/// A menu at a point: beside the pointer, or next to the bar, never off the screen.
pub fn at(st: &State, ctx: Ctx, x: f32, y: f32, s: (f32, f32)) -> Rect {
    let (low, high) = (strip(st, ctx.monitor, Edge::Bottom), strip(st, ctx.monitor, Edge::Top));
    if low > 0.0 && y > ctx.h - low || y < high {
        return above(st, ctx, rect(x, if y < high { high } else { ctx.h - low }, 0.0, 0.0), s, 4.0);
    }
    let top = if y + s.1 > ctx.h - MARGIN { y - s.1 } else { y };
    rect(x.clamp(MARGIN, (ctx.w - s.0 - MARGIN).max(MARGIN)), top.clamp(MARGIN, (ctx.h - s.1 - MARGIN).max(MARGIN)), s.0, s.1)
}
pub fn middle(ctx: Ctx, s: (f32, f32)) -> Rect {
    rect(((ctx.w - s.0) / 2.0).round(), ((ctx.h - s.1) / 2.0 - 12.0).max(MARGIN).round(), s.0, s.1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_compose::Gfx;
    fn screen(w: f32, h: f32) -> (Ctx, State) {
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None };
        (Ctx { apps: 0, monitor: 0, w, h }, State::new(Default::default(), look))
    }
    fn shared() -> Shared {
        Gfx::fonts().unwrap()
    }
    #[test]
    fn folders_open_where_there_is_room() {
        let (ctx, mut st) = screen(1920.0, 1080.0);
        let s = (240.0, 400.0);
        assert_eq!(aside(&st, ctx, rect(10.0, 300.0, 520.0, 34.0), s), rect(526.0, 292.0, 240.0, 400.0));
        assert_eq!(aside(&st, ctx, rect(1400.0, 300.0, 500.0, 34.0), s).right(), 1404.0, "to the left at the edge of the screen");
        assert_eq!(aside(&st, ctx, rect(10.0, 900.0, 520.0, 34.0), s).bottom(), 1080.0 - strip(&st, 0, st.cfg.bar.edge), "above the bar");
        st.cfg.bar.edge = Edge::Top;
        assert_eq!(aside(&st, ctx, rect(10.0, 0.0, 520.0, 34.0), s).y, strip(&st, 0, st.cfg.bar.edge));
    }
    #[test]
    fn each_edge_keeps_its_own_islands_and_opens_away_from_itself() {
        use smooth_core::config::Layout;
        let sh = shared();
        for l in [Layout::Monitors, Layout::Greeting] {
            let (mut ctx, mut st) = screen(1920.0, 1080.0);
            st.cfg.bar.arrange(l);
            st.tasks = (0..5).map(|i| smooth_core::tasks::Task { id: i.to_string(), windows: vec![], pinned: true }).collect();
            let all = islands(&st, &sh, &mut ctx, None);
            let of = |i: Island| all.iter().find(|x| x.0 == i).unwrap().1;
            assert_eq!(ctx.apps, 5, "the other edge has no say in this");
            assert_eq!((of(Island::Start).x, of(Island::Apps).bottom()), (MARGIN, 1080.0));
            assert!((of(Island::Apps).cx() - 960.0).abs() < 1.0);
            let (pill, clock) = (of(Island::Pill), of(Island::Status));
            if l == Layout::Monitors {
                assert!(clock.y < 100.0 && clock.right() > 1900.0 && pill.y > 900.0 && pill.right() > 1900.0);
                assert!(of(Island::Cpu).y < 100.0);
            } else {
                assert!(pill.y < 100.0 && (pill.cx() - 960.0).abs() < 1.0 && clock.y > 900.0 && clock.right() > 1900.0);
            }
            for (i, r) in &all {
                let edge = st.cfg.bar.edge_of(*i);
                for size in [(300.0, 200.0), (640.0, 5000.0)] {
                    let p = popover(&st, ctx, *r, size);
                    assert_eq!(nearest(&st, ctx, p), edge);
                    assert!(all.iter().all(|(_, o)| p.bottom() <= o.y || p.y >= o.bottom()), "{i:?} opens over nothing");
                }
                assert_eq!(above(&st, ctx, *r, (100.0, 40.0), 9.0).y > 540.0, edge == Edge::Bottom);
                // One grows into a panel, and the others stay on the screen.
                let grown = islands(&st, &sh, &mut ctx, Some((*i, (500.0, 400.0))));
                assert!(grown.iter().all(|(_, r)| r.x >= MARGIN && r.right() <= 1920.0 - MARGIN + 0.5 && r.y >= 0.0 && r.bottom() <= 1080.0));
            }
        }
    }
    #[test]
    fn a_dock_stands_on_the_edge_and_keeps_its_space() {
        let sh = shared();
        for (dock, bottom) in [(Dock::Island, 1080.0 - MARGIN - 3.0), (Dock::Modern, 1080.0 - MARGIN), (Dock::Shelf, 1080.0)] {
            let (mut ctx, mut st) = screen(1920.0, 1080.0);
            st.cfg.bar.dock = dock;
            st.tasks = (0..40).map(|i| smooth_core::tasks::Task { id: i.to_string(), windows: vec![], pinned: true }).collect();
            let all = islands(&st, &sh, &mut ctx, None);
            let r = all.iter().find(|i| i.0 == Island::Apps).unwrap().1;
            assert_eq!(r.bottom(), bottom);
            assert!(1080.0 - r.y <= strip(&st, 0, st.cfg.bar.edge) + 4.0, "windows end above it");
            assert!(ctx.apps < 40 && all.iter().all(|i| i.1.x >= 0.0 && i.1.right() <= 1920.0));
            // At the top there is nothing to stand on.
            st.cfg.bar.edge = Edge::Top;
            let r = islands(&st, &sh, &mut ctx, None).into_iter().find(|i| i.0 == Island::Apps).unwrap().1;
            assert!(r.y >= MARGIN && bar::dock(&st) != Dock::Shelf);
        }
    }
    #[test]
    fn tray_only_takes_space_for_visible_pins() {
        let sh = shared();
        let (mut ctx, mut st) = screen(1920.0, 1080.0);
        let original = islands(&st, &sh, &mut ctx, None);
        st.cfg.bar.toggle_tray_pin("app:chat:1");
        assert_eq!(islands(&st, &sh, &mut ctx, None), original);
        let mut icon = smooth_platform::tray::Icon::default();
        icon.pin_key = "app:chat:1".into();
        icon.image = Some(smooth_platform::image::Pixels { w: 1, h: 1, bgra: vec![255; 4] }.into());
        st.tray.push(icon);
        let shown = islands(&st, &sh, &mut ctx, None);
        assert!(shown.iter().any(|(i, r)| *i == Island::Tray && r.w > 0.0));
        st.tray[0].hidden = true;
        assert_eq!(islands(&st, &sh, &mut ctx, None), original);
        st.tray[0].hidden = false;
        assert_eq!(islands(&st, &sh, &mut ctx, None), shown);
        for i in 2..=30 {
            let mut other = st.tray[0].clone();
            other.pin_key = format!("app:chat:{i}");
            st.cfg.bar.toggle_tray_pin(&other.pin_key);
            st.tray.push(other);
        }
        let width = bar::size(&st, &sh, ctx, Island::Tray).0;
        assert!(width > 42.0 && width <= ctx.w * 0.2);
    }

    #[test]
    fn neighbours_make_room_for_an_open_panel() {
        let sh = shared();
        for (w, h) in [(1920.0, 1080.0), (2560.0, 1440.0), (1366.0, 768.0), (1080.0, 1920.0)] {
            for grown in [None, Some((Island::Pill, (456.0, 700.0))), Some((Island::Status, (384.0, 500.0)))] {
                let (mut ctx, st) = screen(w, h);
                let v = islands(&st, &sh, &mut ctx, grown);
                assert!(v.iter().any(|i| i.0 == Island::Pill));
                if let Some((i, s)) = grown {
                    let r = v.iter().find(|x| x.0 == i).unwrap().1;
                    assert_eq!((r.w, r.h), s);
                }
                for (i, r) in &v {
                    assert!(r.x >= 0.0 && r.right() <= w && r.y >= 0.0 && r.bottom() <= h, "{i:?} {r:?} on {w}x{h}");
                }
            }
        }
    }
    #[test]
    fn popovers_clear_the_bar_on_both_edges() {
        let sh = shared();
        for (w, h) in [(1920.0, 1080.0), (1366.0, 768.0), (800.0, 600.0), (540.0, 960.0)] {
            let (mut ctx, mut st) = screen(w, h);
            for edge in [Edge::Bottom, Edge::Top] {
                st.cfg.bar.edge = edge;
                let row = islands(&st, &sh, &mut ctx, None);
                for (_, from) in &row {
                    for size in [(640.0, 740.0), (800.0, 478.0), (384.0, 500.0)] {
                        let r = popover(&st, ctx, *from, size);
                        assert!(r.x >= MARGIN && r.right() <= w - MARGIN && r.y >= MARGIN && r.bottom() <= h - MARGIN, "{r:?} on {w}x{h}");
                        for (_, island) in &row {
                            match edge {
                                Edge::Bottom => assert!(r.bottom() + 10.0 <= island.y),
                                Edge::Top => assert!(r.y >= island.bottom() + 10.0),
                            }
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn start_and_search_share_an_anchor() {
        let (ctx, mut st) = screen(1920.0, 1080.0);
        st.cfg.bar.magnify = false;
        let button = rect(902.0, 1033.0, 36.0, 32.0);
        for size in [(640.0, 615.0), (800.0, 478.0)] {
            let r = popover(&st, ctx, button, size);
            assert_eq!((r.w, r.h), size);
            assert_eq!(r.cx(), button.cx());
            assert_eq!(r.bottom(), ctx.h - MARGIN - bar::PILL_H - 10.0);
        }
    }
    #[test]
    fn the_button_for_the_desktop_goes_to_the_corner() {
        let sh = shared();
        let (mut ctx, mut st) = screen(1536.4, 864.0);
        let before = islands(&st, &sh, &mut ctx, None);
        st.cfg.bar.order.push(Island::ShowDesktop);
        let mut after = islands(&st, &sh, &mut ctx, None);
        let (i, r) = after.pop().unwrap();
        assert_eq!((i, r.w, r.h), (Island::ShowDesktop, bar::H, bar::H));
        assert!((ctx.w - MARGIN - 1.0..=ctx.w - MARGIN).contains(&r.right()));
        assert_eq!(after, before, "the others do not make room for it");
        // It gives way to a panel that needs its place.
        for (w, stays) in [(300.0, true), (1500.0, false)] {
            let v = islands(&st, &sh, &mut ctx, Some((Island::Pill, (w, 500.0))));
            assert_eq!(v.iter().any(|(i, _)| *i == Island::ShowDesktop), stays);
        }
        // Anywhere else, and without room to stand apart, it is one of the row.
        st.cfg.bar.order.rotate_right(1);
        let v = islands(&st, &sh, &mut ctx, None);
        assert_eq!((v[0].0, v[0].1.right() + GAP), (Island::ShowDesktop, v[1].1.x));
        st.cfg.bar.order.rotate_left(1);
        let w = before.iter().map(|b| b.1.w + GAP).sum::<f32>() + 2.0 * MARGIN + bar::H;
        let v = islands(&st, &sh, &mut screen(w, 864.0).0, None);
        assert_eq!(v[v.len() - 2].1.right() + GAP, v[v.len() - 1].1.x);
    }
    #[test]
    fn start_stands_in_the_corner_until_it_is_moved() {
        let sh = shared();
        let (mut ctx, mut st) = screen(1920.0, 1080.0);
        for align in [Align::Center, Align::Left, Align::Right, Align::Spread] {
            st.cfg.bar.align = align;
            let v = islands(&st, &sh, &mut ctx, None);
            assert_eq!((v[0].0, v[0].1.x), (Island::Start, MARGIN), "{align:?}");
            assert!(v.windows(2).all(|w| w[1].1.x >= w[0].1.right() + GAP - 1.0), "{align:?} {v:?}");
        }
        st.cfg.bar.align = Align::Center;
        st.cfg.bar.order.swap(0, 1);
        let v = islands(&st, &sh, &mut ctx, None);
        assert_eq!((v[1].0, v[1].1.x), (Island::Start, v[0].1.right() + GAP));
        assert!(v[0].1.x > MARGIN);
    }
    #[test]
    fn a_full_bar_gives_up_widgets_before_apps() {
        let sh = shared();
        let mut st = screen(0.0, 0.0).1;
        // Those that may stand apart from the row have tests of their own.
        st.cfg.bar.order = Island::ALL.iter().copied().filter(|i| !matches!(i, Island::Start | Island::ShowDesktop)).collect();
        for w in [1920.0, 1366.0, 1080.0, 800.0] {
            let mut ctx = screen(w, 900.0).0;
            let v = islands(&st, &sh, &mut ctx, None);
            for must in [Island::Pill, Island::Status] {
                assert!(v.iter().any(|i| i.0 == must), "{must:?} on {w}");
            }
            let (first, last) = (v[0].1, v[v.len() - 1].1);
            assert!(first.x >= MARGIN && (first.x - (w - last.right())).abs() <= 1.0, "{first:?} {last:?} on {w}");
        }
    }
    #[test]
    fn panels_and_menus_stay_on_the_screen() {
        let (ctx, st) = screen(1366.0, 768.0);
        for x in [0.0, 700.0, 1366.0] {
            let r = above(&st, ctx, rect(x, 720.0, 40.0, 40.0), (400.0, 600.0), 10.0);
            assert!(r.x >= MARGIN && r.right() <= ctx.w - MARGIN && r.y >= MARGIN && r.bottom() < 720.0);
            let r = at(&st, ctx, x, 767.0, (200.0, 300.0));
            assert!(r.x >= MARGIN && r.right() <= ctx.w - MARGIN && r.bottom() <= ctx.h);
        }
    }
}
