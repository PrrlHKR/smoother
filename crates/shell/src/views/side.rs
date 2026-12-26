//! Folders that open to the side of the classic Start, and of each other.
use crate::layout::{strip, MARGIN};
use crate::state::*;
use crate::ui::*;
use smooth_compose::painter::Shared;
use smooth_core::config::Edge;
use smooth_core::i18n::tr;
use smooth_core::Rect;

/// What the keys of folders in "All programs" begin with; the others are places on this computer.
pub const PROGRAMS: &str = "programs:";
const LINE: f32 = 30.0;
const PAD: f32 = 8.0;
pub const ARROW: f32 = 24.0;

struct Row {
    name: String,
    icon: Option<IconRef>,
    act: Act,
    alt: Act,
    /// The key of what it opens to the side.
    side: Option<String>,
}

/// Whether the contents are known already.
pub fn ready(st: &State, key: &str) -> bool {
    key.starts_with(PROGRAMS) || st.folders.contains_key(key)
}

fn rows(st: &State, key: &str) -> Vec<Row> {
    let file = |path: &str| if path.contains(":\\") || path.starts_with("\\\\") { Act::Open(What::Menu(Menu::File(path.into()))) } else { Act::None };
    if let Some(place) = key.strip_prefix(PROGRAMS) {
        let Some(f) = st.programs.at(place) else { return vec![] };
        let item = |(name, opens): &(String, String)| {
            // An app of the Store is known by its id.
            let app = st.app(opens).is_some();
            Row {
                name: name.clone(),
                icon: Some(if app { IconRef::App(opens.clone()) } else { IconRef::File(opens.clone()) }),
                act: if app { Act::Launch(opens.clone()) } else { Act::Url(opens.clone()) },
                alt: if app { Act::Open(What::Menu(Menu::StartApp(opens.clone()))) } else { file(opens) },
                side: None,
            }
        };
        let folder = |f: &smooth_core::programs::Folder| {
            let key = format!("{PROGRAMS}{place}\\{}", f.name.to_lowercase());
            Row { name: f.name.clone(), icon: None, act: Act::Side(key.clone()), alt: Act::None, side: Some(key) }
        };
        return f.items.iter().map(item).chain(f.folders.iter().map(folder)).collect();
    }
    let row = |e: &smooth_platform::folders::Entry| Row {
        name: e.name.clone(),
        icon: Some(if e.icon.is_empty() { IconRef::Glyph(if e.folder { g::FOLDER } else { g::FILE }) } else { IconRef::File(e.icon.clone()) }),
        act: Act::Url(e.opens.clone()),
        alt: file(&e.opens),
        side: e.folder.then(|| e.opens.clone()),
    };
    st.folders.get(key).into_iter().flatten().map(row).collect()
}

pub fn size(st: &State, sh: &Shared, ctx: Ctx, key: &str) -> (f32, f32) {
    let v = rows(st, key);
    // The longest names decide; measuring hundreds of short ones would change nothing.
    let mut names: Vec<&str> = v.iter().map(|r| r.name.as_str()).collect();
    names.sort_by_key(|n| std::cmp::Reverse(n.chars().count()));
    let w = names.iter().take(6).map(|n| sh.measure(n, 12.5, 400, None).0).fold(110.0, f32::max).min(250.0);
    let h = v.len().max(1) as f32 * LINE + 2.0 * PAD;
    (w.ceil() + 2.0 * PAD + 45.0 + ARROW, h.min(ctx.h - strip(st, ctx.monitor, Edge::Bottom) - strip(st, ctx.monitor, Edge::Top) - 2.0 * MARGIN))
}

pub fn draw(ui: &mut Ui, key: &str) {
    let a = ui.p.area().inset(PAD, PAD);
    match rows(ui.st, key).len() {
        0 => ui.center(tr("Nothing here"), a, 12.5, 400, ui.c.faint),
        n => ui.out.body = Some((a, n as f32 * LINE)),
    }
}

pub fn body(ui: &mut Ui, key: &str) {
    let c = ui.c;
    let mut a = ui.p.area();
    for row in rows(ui.st, key) {
        let mut r = a.cut_top(LINE);
        if let Some(key) = &row.side {
            opener(ui, &mut r, key, &row.name, 8.0);
        }
        let s = ui.spot(r, &row.name, 8.0, row.act);
        s.alt = row.alt;
        s.side = row.side;
        r.cut_left(8.0);
        let pic = r.cut_left(20.0).center(20.0, 20.0);
        match &row.icon {
            Some(IconRef::Glyph(x)) => ui.p.icon(*x, pic, 16.0, c.dim),
            Some(i) => ui.picture(i, pic),
            None => ui.p.icon(g::FOLDER, pic, 16.0, c.warn),
        }
        r.cut_left(9.0);
        ui.text(&row.name, r, 12.5, 400, c.text);
    }
}

/// The arrow at the end of a line that opens to the side. It is cut off the line, which lights up while it is open.
pub fn opener(ui: &mut Ui, r: &mut Rect, key: &str, name: &str, round: f32) {
    let open = ui.st.sides.iter().any(|k| k == key);
    if open {
        ui.p.fill(*r, round, ui.c.track);
    }
    let arrow = r.cut_right(ARROW);
    let s = ui.spot(arrow, &tr("Open {} to the side").replace("{}", name), round, Act::Side(key.into()));
    s.role = Role::Toggle(open);
    s.side = Some(key.into());
    ui.p.icon(g::RIGHT, arrow, 9.0, ui.c.dim);
}
