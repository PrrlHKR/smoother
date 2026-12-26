//! Start the way Windows 7 had it, after the menu of Open-Shell: programs on the left with the search below them, places on
//! the right, and a button that turns the computer off.
use super::start::{pinned, searching, ROWS};
use crate::state::*;
use crate::ui::*;
use smooth_core::color::Color;
use smooth_core::i18n::tr;
use smooth_core::{rect, Rect};

const PAD: f32 = 10.0;
const SIDE: f32 = 176.0;
/// A program, and a line of the tree of all of them.
const ROW: f32 = 40.0;
const LINE: f32 = 30.0;
const PLACE: f32 = 34.0;

pub fn size(ctx: Ctx) -> (f32, f32) {
    (520.0f32.min(ctx.w - 24.0), 590.0f32.min(ctx.h - 24.0))
}

pub fn draw(ui: &mut Ui) {
    let c = ui.c;
    let mut a = ui.p.area().inset(PAD, PAD);
    let side = a.cut_right(SIDE);
    a.cut_right(PAD);
    ui.p.fill(a, 18.0, if c.dark { Color::BLACK.alpha(0.26) } else { Color::WHITE.alpha(0.72) });
    let mut a = a.inset(8.0, 8.0);
    ui.field(a.cut_bottom(38.0), Field::Search, tr("Search programs and files"), Some(g::SEARCH), 13.5);
    a.cut_bottom(8.0);
    if searching(ui.st) {
        results(ui, a);
    } else {
        let all = ui.st.all_programs;
        let foot = a.cut_bottom(34.0);
        turn(ui, foot, all);
        ui.p.fill(rect(a.x + 8.0, a.bottom() - 5.0, a.w - 16.0, 1.0), 0.0, c.track);
        a.cut_bottom(10.0);
        if all {
            ui.out.body = Some((a, ui.st.programs.rows(&ui.st.unfolded).len() as f32 * LINE));
        } else {
            programs(ui, a);
        }
    }
    places(ui, side);
}

/// The line that leads to all programs, or back.
fn turn(ui: &mut Ui, mut r: Rect, all: bool) {
    let c = ui.c;
    let (label, glyph) = if all { (tr("Back"), g::LEFT) } else { (tr("All programs"), g::RIGHT) };
    ui.spot(r, label, 10.0, Act::AllPrograms(!all));
    r.cut_left(10.0);
    ui.p.icon(glyph, r.cut_left(18.0), 11.0, c.dim);
    r.cut_left(10.0);
    ui.text(label, r, 13.0, 600, c.text);
}

fn program(ui: &mut Ui, r: Rect, id: &str) {
    let name = ui.st.app_name(id);
    let mut r = r.inset(0.0, 1.0);
    ui.spot(r, &name, 10.0, Act::Launch(id.into())).alt = Act::Open(What::Menu(Menu::StartApp(id.into())));
    r.cut_left(8.0);
    let key = ui.st.cfg.bar.icons.get(id).map_or(id, |s| s.as_str());
    ui.picture(&IconRef::App(key.into()), r.cut_left(28.0).center(28.0, 28.0));
    r.cut_left(10.0);
    ui.text(&name, r, 13.0, 400, ui.c.text);
}

/// What is pinned, and below a line what is used most.
fn programs(ui: &mut Ui, mut a: Rect) {
    let st = ui.st;
    let room = (a.h / ROW) as usize;
    let pins = pinned(st);
    if pins.is_empty() {
        ui.text(tr("Right-click an app to pin it here"), a.cut_top(ROW).inset(8.0, 0.0), 12.5, 400, ui.c.faint);
    }
    // A few places stay free for what is used now.
    let shown = pins.len().min(room.saturating_sub(3));
    for id in &pins[..shown] {
        program(ui, a.cut_top(ROW), id);
    }
    let line = a.cut_top(9.0);
    let most: Vec<_> = st.screen.most(st.today().add(-14)).into_iter().filter(|id| !pins.contains(id) && st.app(id).is_some()).take((a.h / ROW) as usize).collect();
    if !most.is_empty() {
        ui.p.fill(rect(line.x + 8.0, line.cy(), line.w - 16.0, 1.0), 0.0, ui.c.track);
    }
    for id in most {
        program(ui, a.cut_top(ROW), &id);
    }
}

/// All programs, as a tree.
pub fn body(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area();
    for row in st.programs.rows(&st.unfolded) {
        let whole = a.cut_top(LINE);
        let mut r = whole;
        r.cut_left(8.0 + row.depth as f32 * 18.0);
        let pic = r.cut_left(20.0).center(20.0, 20.0);
        r.cut_left(9.0);
        match row.opens {
            // An app of the Store, known by its id.
            Some(id) if st.app(id).is_some() => {
                ui.spot(whole, row.name, 8.0, Act::Launch(id.into())).alt = Act::Open(What::Menu(Menu::StartApp(id.into())));
                ui.picture(&IconRef::App(id.into()), pic);
            }
            Some(path) => {
                ui.spot(whole, row.name, 8.0, Act::Url(path.into())).alt = Act::Open(What::Menu(Menu::File(path.into())));
                ui.picture(&IconRef::File(path.into()), pic);
            }
            None => {
                ui.spot(whole, row.name, 8.0, Act::Fold(row.key)).role = Role::Toggle(row.open);
                ui.p.icon(g::FOLDER, pic, 16.0, c.warn);
            }
        }
        ui.text(row.name, r, 12.5, if row.open { 600 } else { 400 }, c.text);
    }
}

fn results(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    if st.results.is_empty() {
        return ui.empty(a, g::SEARCH, tr("Nothing found"), st.draft(Field::Search));
    }
    let high = (a.h / ROWS as f32).min(52.0);
    for (i, h) in st.results.iter().take(ROWS).enumerate() {
        let q = a.cut_top(high).inset(0.0, 1.5);
        if i == st.selected {
            ui.out.ring = Some((q, 10.0));
        }
        let s = ui.spot(q, &format!("{}. {}", h.title, h.kind), 10.0, Act::Result(i));
        s.role = Role::Radio(i == st.selected);
        s.alt = match (&h.act, &h.icon) {
            (Act::Launch(id), _) => Act::Open(What::Menu(Menu::StartApp(id.clone()))),
            (_, IconRef::File(p)) => Act::Open(What::Menu(Menu::File(p.clone()))),
            _ => Act::None,
        };
        let mut r = q.inset(8.0, 0.0);
        ui.picture(&h.icon, r.cut_left(28.0).center(26.0, 26.0));
        r.cut_left(10.0);
        let sub = if h.sub.is_empty() { h.kind } else { &h.sub };
        ui.text(&h.title, rect(r.x, r.cy() - 18.0, r.w, 19.0), 13.0, 600, c.text);
        ui.text(sub, rect(r.x, r.cy() + 1.0, r.w, 16.0), 11.0, 400, c.dim);
    }
}

fn places(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let mut foot = a.cut_bottom(38.0);
    let arrow = foot.cut_right(38.0);
    foot.cut_right(4.0);
    ui.button(foot, None, tr("Shut down"), Kind::Normal, Act::Session(Session::ShutDown));
    ui.button(arrow, Some(g::RIGHT), "", Kind::Normal, Act::Open(What::Menu(Menu::Power))).label = tr("Power").into();
    a.cut_bottom(8.0);

    let name = if st.user.is_empty() { &st.cfg.general.name } else { &st.user };
    let head = a.cut_top(82.0);
    let pic = rect(head.cx() - 24.0, head.y + 4.0, 48.0, 48.0);
    ui.p.fill(pic, 14.0, c.accent);
    let initial: String = name.chars().next().unwrap_or('S').to_uppercase().collect();
    ui.center(&initial, pic, 21.0, 600, c.on_accent);
    ui.center(name, rect(head.x, pic.bottom() + 5.0, head.w, 20.0), 13.0, 600, c.text);
    ui.spot(head.inset(0.0, 0.0), tr("Account settings"), 14.0, Act::Url("ms-settings:yourinfo".into()));
    a.cut_top(4.0);

    let url = |s: &str| Act::Url(s.into());
    let groups = [
        vec![(tr("Documents"), url("shell:Personal")), (tr("Pictures"), url("shell:My Pictures")), (tr("Music"), url("shell:My Music")), (tr("Downloads"), url("shell:Downloads"))],
        vec![
            (tr("This PC"), url("shell:MyComputerFolder")),
            (tr("Control Panel"), url("control.exe")),
            (tr("Devices and printers"), url("ms-settings:printers")),
            (tr("Windows settings"), url("ms-settings:")),
        ],
        vec![(tr("Run…"), Act::RunDialog)],
    ];
    for (i, group) in groups.into_iter().enumerate() {
        if i > 0 {
            let line = a.cut_top(9.0);
            ui.p.fill(rect(line.x + 10.0, line.cy(), line.w - 20.0, 1.0), 0.0, c.track);
        }
        for (label, act) in group {
            // A low screen shows fewer.
            if a.h < PLACE {
                return;
            }
            let r = a.cut_top(PLACE);
            ui.spot(r.inset(0.0, 1.0), label, 10.0, act);
            ui.text(label, r.inset(12.0, 0.0), 13.0, 400, c.text);
        }
    }
}
