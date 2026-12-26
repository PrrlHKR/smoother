//! Moving the islands: a handle on each of them, a small panel to add the others, and a picture of where they all are.
use super::settings::island_name;
use crate::state::*;
use crate::ui::*;
use smooth_core::color::Color;
use smooth_core::config::{Align, Bar, Config, Edge, Island};
use smooth_core::i18n::tr;
use smooth_core::layout::{arrange, groups, Item};
use smooth_core::{rect, Rect};
use std::rc::Rc;

const W: f32 = 560.0;
const CHIP: f32 = 34.0;
const COLUMNS: usize = 3;
const BADGE: f32 = 16.0;

fn glyph(i: Island) -> char {
    match i {
        Island::Start => g::WINDOW,
        Island::Status => g::CLOCK,
        Island::Pill => g::HOME,
        Island::Apps => g::APPS,
        Island::Memory => g::MEMORY,
        Island::Cpu => g::CPU,
        Island::Disk => g::DISK,
        Island::Network => g::NETWORK,
        Island::Ai => g::BOLT,
        Island::Github => g::CODE,
        Island::ScreenTime => g::TIMER,
        Island::Wallpaper => g::PICTURE,
        Island::Tray => g::MORE,
        Island::ShowDesktop => g::SCREEN,
    }
}
/// A change to the islands of one screen.
pub fn change(screen: &str, f: impl Fn(&mut Bar) + 'static) -> Rc<dyn Fn(&mut Config)> {
    let screen = screen.to_string();
    Rc::new(move |c: &mut Config| c.bar.change(&screen, |b| f(b)))
}

/// A sign that lights up from below.
fn glyph_on(ui: &mut Ui, i: Island, r: Rect, g: char, col: Color) {
    ui.out.sprites.push(Sprite { key: format!("sign:{i:?}:{g}"), r, draw: Drawn::Glyph(g, col), magnify: false });
}
/// What an island looks like while it can be moved: held anywhere, and taken away with the cross.
pub fn handles(ui: &mut Ui, i: Island) {
    let (st, c, a, m) = (ui.st, ui.c, ui.p.area(), ui.ctx.monitor);
    // Nothing in it moves or can be pressed, so its pictures become part of it.
    for s in std::mem::take(&mut ui.out.sprites).into_iter().filter(|s| s.key != super::bar::LIT) {
        draw_sprite(ui.p, &c, &s.draw, s.r);
    }
    ui.out = Out::default();
    let round = super::radius(st, m, &What::Island(i), a.h).max(10.0).min(a.w.min(a.h) / 2.0);
    ui.p.stroke(a.inset(0.5, 0.5), round, 1.5, c.accent.alpha(0.8));
    ui.spot(a, &format!("{}: {}", tr("Move islands"), island_name(i)), round, Act::None);
    let hold = rect(a.x + 2.0, a.y + 2.0, BADGE, BADGE);
    ui.p.circle(hold.cx(), hold.cy(), BADGE / 2.0, c.accent);
    ui.p.icon(g::MOVE, hold, 9.0, c.on_accent);
    if Config::steps(i) > 1 {
        // At the end it grows towards.
        let bar = st.bar_on(m);
        let back = grows_back(bar, i);
        let r = match bar.edge_of(i).upright() {
            true => rect(a.x, if back { a.y } else { a.bottom() - 12.0 }, a.w, 12.0),
            false => rect(if back { a.x } else { a.right() - 12.0 }, a.y + BADGE + 2.0, 12.0, a.h - BADGE - 2.0),
        };
        let grip = if r.w > r.h { r.center(18.0, 4.0) } else { r.center(4.0, 14.0) };
        ui.p.fill(grip, 2.0, c.accent);
        let s = ui.spot(r, &format!("{}: {}", tr("Size"), island_name(i)), 4.0, Act::Resize(i));
        s.mark = Some((grip.inset(-1.0, -1.0), c.text));
    }
    if !i.fixed() {
        let r = rect(a.right() - 2.0 - BADGE, a.y + 2.0, BADGE, BADGE);
        ui.p.circle(r.cx(), r.cy(), BADGE / 2.0, smooth_core::color::rgb(0x3a3d46));
        glyph_on(ui, i, r, g::CLOSE, Color::WHITE);
        let s = ui.spot(r, &format!("{}: {}", tr("Remove"), island_name(i)), BADGE / 2.0, Act::Set(change(st.screen_name(m), move |b| b.show_everywhere(i, false))));
        s.mark = Some((r, c.bad));
    }
}

/// Whether an island gets larger towards the left, or upwards.
pub fn grows_back(bar: &Bar, i: Island) -> bool {
    if bar.split() {
        bar.along(i) == Align::Right
    } else {
        bar.align == Align::Right
    }
}
/// The islands that can be taken away and added again.
fn optional(st: &State) -> Vec<Island> {
    // Icons of the tray come with the first that is chosen for it.
    Island::ALL.iter().copied().filter(|i| !i.fixed() && (*i != Island::Tray || !st.cfg.bar.tray_pins.is_empty())).collect()
}
pub fn size(st: &State) -> (f32, f32) {
    let rows = optional(st).len().div_ceil(COLUMNS) as f32;
    (W, 200.0 + rows * (CHIP + 8.0) + if st.bars.len() > 1 { 48.0 } else { 0.0 })
}
pub fn draw(ui: &mut Ui) {
    let (st, c, m) = (ui.st, ui.c, ui.ctx.monitor);
    let screen = st.screen_name(m).to_string();
    let mut a = ui.p.area().inset(24.0, 20.0);
    ui.text(tr("Move islands"), a.cut_top(30.0), 20.0, 600, c.text);
    let mut words = a.cut_top(64.0);
    for t in [tr("Drag an island to any edge of the screen. The cross takes one away; add it again here."), tr("Pull the small bar at its end to change its size.")] {
        let h = ui.para(t, words, 13.0, c.dim);
        words.cut_top(h + 2.0);
    }
    if st.bars.len() > 1 {
        let own = st.cfg.bar.own.contains_key(&screen);
        ui.segments(a.cut_top(38.0), &choice(&screen, own));
        a.cut_top(10.0);
    }
    let mut foot = a.cut_bottom(40.0);
    let done = foot.cut_right(120.0);
    ui.button(done, None, tr("Done"), Kind::Primary, Act::Close);
    ui.text(tr("Closes by itself after 30 seconds without a change"), foot, 12.0, 400, c.faint);
    a.cut_top(4.0);
    let bar = st.bar_on(m);
    for row in optional(st).chunks(COLUMNS) {
        let line = a.cut_top(CHIP);
        a.cut_top(8.0);
        for (i, r) in row.iter().copied().zip(line.columns(COLUMNS, 8.0)) {
            let on = bar.shows(i, &screen);
            ui.p.fill(r, CHIP / 2.0, if on { c.track } else { c.well });
            let mut q = r.inset(12.0, 0.0);
            let sign = q.cut_right(14.0).center(22.0, 22.0);
            glyph_on(ui, i, sign, if on { g::CLOSE } else { g::ADD }, c.text);
            ui.p.icon(glyph(i), q.cut_left(18.0), 14.0, if on { c.text } else { c.faint });
            q.cut_left(8.0);
            ui.text(island_name(i), q, 12.5, 400, if on { c.text } else { c.dim });
            let s = ui.spot(r, island_name(i), CHIP / 2.0, Act::Set(change(&screen, move |b| b.show_everywhere(i, !on))));
            s.role = Role::Toggle(on);
            s.mark = Some((sign, if on { c.bad } else { c.accent }));
        }
    }
}
/// Whether a screen shares its islands.
pub fn choice(screen: &str, own: bool) -> [(String, bool, Act); 2] {
    let to = |own: bool| {
        let screen = screen.to_string();
        Act::Set(Rc::new(move |c: &mut Config| c.bar.part(&screen, own)))
    };
    [(tr("Same on every screen").into(), !own, to(false)), (tr("Own set for this screen").into(), own, to(true))]
}

/// A small screen with the islands of a real one.
pub fn picture(ui: &mut Ui, r: Rect, bar: &Bar, screen: &str) {
    let c = ui.c;
    ui.p.fill(r, 12.0, c.well);
    ui.p.stroke(r, 12.0, 1.0, c.line);
    let own = |i: &Island| match i {
        Island::Apps => 64.0,
        Island::Pill => 44.0,
        Island::Status => 32.0,
        _ => 20.0,
    };
    const THICK: f32 = 20.0;
    for edge in Edge::ALL {
        let here: Vec<Island> = bar.order.iter().copied().filter(|i| bar.edge_of(*i) == *edge && bar.shows(*i, screen)).collect();
        if here.is_empty() {
            continue;
        }
        let tall = edge.upright();
        let clear = |e: Edge| if tall && bar.uses(e, screen) { THICK + 4.0 } else { 0.0 };
        let (from, room) = if tall { (clear(Edge::Top), r.h - clear(Edge::Top) - clear(Edge::Bottom)) } else { (0.0, r.w) };
        let whole: f32 = here.iter().map(|i| own(i) + 4.0).sum();
        let k = ((room - 12.0) / whole).min(1.0);
        let items: Vec<_> = here.iter().map(|i| Item { kind: *i, w: own(i) * k }).collect();
        let placed = if bar.split() {
            groups(&items.iter().map(|i| (*i, bar.along(i.kind))).collect::<Vec<_>>(), room, 4.0 * k, 6.0)
        } else {
            let corners = (here.first() == Some(&Island::Start), here.last() == Some(&Island::ShowDesktop));
            arrange(&items, room, 4.0 * k, 6.0, bar.align, corners)
        };
        for p in placed {
            let along = from + p.x;
            let q = match edge {
                Edge::Bottom => rect(r.x + along, r.bottom() - 6.0 - THICK, p.w, THICK),
                Edge::Top => rect(r.x + along, r.y + 6.0, p.w, THICK),
                Edge::Left => rect(r.x + 6.0, r.y + along, THICK, p.w),
                Edge::Right => rect(r.right() - 6.0 - THICK, r.y + along, THICK, p.w),
            };
            ui.p.fill(q, 7.0, if p.kind.fixed() { c.accent.alpha(0.35) } else { c.track });
            ui.p.icon(glyph(p.kind), q, 11.0_f32.min(q.w - 2.0).min(q.h - 2.0), c.text);
        }
    }
}
