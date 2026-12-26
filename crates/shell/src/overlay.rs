//! One screen: its two windows, the islands and whatever is open above them.
use crate::clips::Flight;
use crate::layout;
use crate::state::*;
use crate::surface::{px, Cx, Place, Surface};
use crate::ui::{Ctx, Spot};
use crate::views;
use crate::win;
use smooth_compose::parts::{Frame, Lens};
use smooth_compose::play::{Away, Carrier, Held, Touch};
use smooth_compose::{Backdrop, Bitmap, Gfx, GlassStyle, Layer, Thumbs};
use smooth_core::config::{Edge, Island, StartMenu};
use smooth_core::{rect, Rect};
use smooth_motion::Motion;
use smooth_platform::taskbar::Strip;
use smooth_platform::util::Monitor;
use smooth_platform::wins::Landing;
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::*;

/// Something open on a screen.
#[derive(Clone, Debug, PartialEq)]
pub struct Panel {
    pub what: What,
    pub monitor: isize,
    /// What it belongs to: an island, a button, the point of a click.
    pub from: Rect,
}

/// A window taken from the bar by its picture, on its way to another place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cargo {
    pub win: isize,
    /// The pointer, on the desktop, and where on the picture it holds it, in units of the interface.
    pub at: (i32, i32),
    pub grip: (f32, f32),
    /// The part of the desktop where letting go puts it back.
    pub home: Rect,
    /// Where it goes when it is let go now, if anywhere.
    pub to: Option<Landing>,
}

/// Which island a panel grows out of, if it does.
pub fn grows_from(st: &State, w: &What) -> Option<Island> {
    if floats(st, w) {
        None
    } else {
        panel_owner(w)
    }
}
/// Whether it opens beside the bar, over the button it belongs to. The classic Start always does.
pub fn floats(st: &State, w: &What) -> bool {
    panel_owner(w).is_some() && (st.cfg.bar.floating_panels || *w == What::Start && st.cfg.bar.start_menu == StartMenu::Classic)
}

/// The island that normally expands, even when the panel is set to float.
pub fn panel_owner(w: &What) -> Option<Island> {
    match w {
        What::Home | What::Start | What::Code | What::Clips | What::Shot | What::Update => Some(Island::Pill),
        What::Quick(_) => Some(Island::Status),
        _ => None,
    }
}
pub fn in_the_middle(w: &What) -> bool {
    matches!(w, What::Settings(_) | What::Welcome(_) | What::Arrange | What::Switcher)
}

/// An island that is being dragged, with the pointer in its middle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lifted {
    pub island: Island,
    pub x: f32,
    pub y: f32,
    /// Pulled off its edge, so it lands wherever it is let go.
    pub out: bool,
}

/// Where something can snap to while it is being dragged.
#[derive(Clone, Debug, PartialEq)]
pub struct Guides {
    pub marks: Vec<Rect>,
    /// Where it would go now.
    pub on: Option<Rect>,
    /// Marks for sizes instead of outlines of places.
    pub ticks: bool,
    /// What the marks were worked out for.
    pub order: Vec<Island>,
}

/// The point of an island that stays while it grows.
fn rests(e: Edge) -> (f32, f32) {
    match e {
        Edge::Bottom => (0.5, 1.0),
        Edge::Top => (0.5, 0.0),
        Edge::Left => (0.0, 0.5),
        Edge::Right => (1.0, 0.5),
    }
}
/// From how far a place pulls at an island.
const PULL: f32 = 240.0;
/// An island held at `r` is drawn towards its place `to`: how far it goes along, and how far its sides reach out,
/// the ones that are nearer more than the others.
fn tug(r: Rect, to: Rect) -> ((f32, f32), [f32; 5]) {
    let (dx, dy) = (to.cx() - r.cx(), to.cy() - r.cy());
    let t = (1.0 - dx.hypot(dy) / PULL).clamp(0.0, 1.0);
    let t = t * t * (3.0 - 2.0 * t);
    let by = (dx * 0.35 * t, dy * 0.35 * t);
    let at = r.offset(by.0, by.1);
    // `d`: how far this side has to go; `way`: towards the place, seen from this side.
    let side = |own: f32, there: f32, now: f32, way: f32| own + (there - own) * t * (0.5 + 0.2 * (way / 40.0).clamp(-1.0, 1.0)) - now;
    let left = side(r.x, to.x, at.x, -dx);
    let right = side(r.right(), to.right(), at.right(), dx);
    let top = side(r.y, to.y, at.y, -dy);
    let bottom = side(r.bottom(), to.bottom(), at.bottom(), dy);
    // Rounder on the way, and as it was once it is there.
    (by, [-left, right, -top, bottom, 56.0 * t * (1.0 - t)])
}

/// How much of the bar a screen shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Here,
    /// Only the pill, because it has something to say.
    Pill,
    /// Nothing of it, but there is a panel in the middle of the screen.
    Panel,
    /// Nothing at all, and the window is gone too.
    Gone,
}

/// What decides about that.
#[derive(Clone, Copy, Debug, Default)]
pub struct Scene {
    /// The bar is not wanted right now.
    pub away: bool,
    /// The pointer called it back.
    pub revealed: bool,
    /// Something belonging to the bar is open.
    pub used: bool,
    pub middle: bool,
    pub news: bool,
}
impl Side {
    pub fn of(s: Scene) -> Side {
        match s {
            _ if !s.away || s.revealed || s.used => Side::Here,
            _ if s.news => Side::Pill,
            _ if s.middle => Side::Panel,
            _ => Side::Gone,
        }
    }
    pub fn shows(self, i: Island) -> bool {
        match self {
            Side::Here => true,
            Side::Pill => i == Island::Pill,
            Side::Panel | Side::Gone => false,
        }
    }
}

#[derive(Default, Clone)]
pub struct Shown {
    pub panel: Option<Panel>,
    pub menu: Option<Panel>,
    /// Folders open to the side of Start, each from the one before.
    pub sides: Vec<Panel>,
    pub tip: Option<Panel>,
    /// The colour preview outlives hover and the bar itself.
    pub picker: Option<Panel>,
    /// An island under the pointer while it is being dragged, and the pointer's place.
    pub held: Option<Lifted>,
    pub cargo: Option<Cargo>,
}

/// The layers of a screen, from the top.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Menu,
    /// The first opens from Start, the next from the first.
    Side(u8),
    Sheet,
    Pop,
    Bar(Island),
}

pub struct Overlay {
    pub m: Monitor,
    pub scale: f32,
    pub ctx: Ctx,
    pub show: isize,
    pub input: isize,
    pub input_bounds: (i32, i32, i32, i32),
    gfx: Rc<Gfx>,
    _target: DesktopWindowTarget,
    /// The islands, and what opens above them.
    bars: ContainerVisual,
    panels: ContainerVisual,
    touch: Touch,
    style: GlassStyle,
    wall: Option<Layer>,
    lens: Lens,
    thumbs: Thumbs,
    thumbs_at: Option<Instant>,
    thumbs_for: Vec<(isize, Rect)>,
    /// The edge the popover belongs to.
    pop_edge: Edge,
    /// One for each edge, with a window of its own.
    strips: Vec<(Edge, isize, Strip)>,
    strip_at: Option<Instant>,
    pub bar: Vec<(Island, Surface)>,
    /// What takes each of them over the edge and back.
    carriers: Vec<(Island, Carrier)>,
    pop: Option<Surface>,
    sheet: Option<Surface>,
    menu: Option<Surface>,
    pub sides: Vec<Surface>,
    tip: Option<Surface>,
    /// The picture under the pointer, and the outline and the shade of the place the window goes to.
    cargo: Option<Surface>,
    target: Option<[Frame; 2]>,
    /// What the glass around the apps was last set up for.
    spread: String,
    guides: Option<(Guides, Vec<Frame>, Vec<Frame>)>,
    leaving: Vec<(Surface, Option<Carrier>)>,
    /// Drag previews fading out after a drop, and when to remove them.
    fading_drags: Vec<(ContainerVisual, Instant)>,
    /// Only one screenshot can own the pill. Fading clipboard drags are independent.
    shot_flight: Option<ContainerVisual>,
    /// What is being dragged out of the stash.
    held: Option<Held>,
    region: Vec<(i32, i32, i32, i32, i32)>,
    pub side: Side,
    /// The pill is out without the others, so it takes the middle of the screen.
    alone: bool,
    /// What was out of sight goes to its new place unseen.
    unseen: bool,
    /// Something is full screen here, and the edge belongs to it.
    kept_off: bool,
    hide_at: Option<Instant>,
}

impl Overlay {
    pub fn new(gfx: &Rc<Gfx>, st: &State, m: &Monitor) -> Result<Overlay> {
        let (show, input) = win::pair(m.x, m.y, m.w, m.h)?;
        Self::inside(gfx, st, m, show, input).inspect_err(|_| {
            win::destroy(input);
            win::destroy(show);
        })
    }
    fn inside(gfx: &Rc<Gfx>, st: &State, m: &Monitor, show: isize, input: isize) -> Result<Overlay> {
        let scale = m.scale * st.cfg.general.size.factor();
        let c = &gfx.compositor;
        // Not the topmost layer: live pictures of windows go above it.
        let target = unsafe { c.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(smooth_platform::util::hwnd(show), false)? };
        let root = c.CreateContainerVisual()?;
        target.SetRoot(&root)?;
        let (bars, panels) = (c.CreateContainerVisual()?, c.CreateContainerVisual()?);
        let glow = st.pal.accent;
        let touch = Touch::new(gfx, (620.0 * scale, 150.0 * scale), glow.alpha(0.55))?;
        root.Children()?.InsertAtTop(&touch.visual)?;
        root.Children()?.InsertAtTop(&bars)?;
        root.Children()?.InsertAtTop(&panels)?;
        let o = Overlay {
            ctx: Ctx { apps: 0, monitor: m.id, w: m.w as f32 / scale, h: m.h as f32 / scale },
            m: m.clone(),
            scale,
            show,
            input,
            input_bounds: (0, 0, 1, 1),
            gfx: gfx.clone(),
            _target: target,
            bars,
            panels,
            touch,
            style: GlassStyle::new(gfx, Backdrop::Solid, scale, Self::shadow(st))?,
            wall: None,
            lens: Lens::new(gfx)?,
            thumbs: Thumbs::new(show),
            thumbs_at: None,
            thumbs_for: vec![],
            pop_edge: Edge::Bottom,
            strips: vec![],
            strip_at: None,
            bar: vec![],
            carriers: vec![],
            pop: None,
            sheet: None,
            menu: None,
            sides: vec![],
            tip: None,
            cargo: None,
            target: None,
            spread: String::new(),
            guides: None,
            leaving: vec![],
            fading_drags: vec![],
            shot_flight: None,
            held: None,
            region: vec![],
            side: Side::Here,
            alone: false,
            unseen: false,
            kept_off: false,
            hide_at: None,
        };
        win::visible(show, true);
        win::visible(input, true);
        Ok(o)
    }
    fn shadow(st: &State) -> f32 {
        if st.pal.dark {
            1.0
        } else {
            0.55
        }
    }
    /// Pixels of the window as units of the interface.
    pub fn point(&self, x: i32, y: i32) -> (f32, f32) {
        (x as f32 / self.scale, y as f32 / self.scale)
    }
    /// Pixels of the desktop as units of the interface on this screen.
    pub fn desktop_point(&self, sx: i32, sy: i32) -> (f32, f32) {
        self.point(sx - self.m.x, sy - self.m.y)
    }

    /// Glass made of a blurred picture of the wallpaper; `None` for live blur or a plain colour.
    pub fn restyle(&mut self, st: &State, motion: Motion, solid: bool, wall: Option<&Rc<Bitmap>>) -> Result<()> {
        let backdrop = match wall {
            _ if solid => Backdrop::Solid,
            Some(b) => {
                let l = self.gfx.layer()?;
                l.paint(b.w as f32, b.h as f32, 1.0, |p| p.image(b, p.area(), 0.0, 1.0))?;
                l.stretch()?;
                let brush = l.brush().cast()?;
                self.wall = Some(l);
                Backdrop::Wallpaper(brush)
            }
            None => Backdrop::Live,
        };
        self.style = GlassStyle::new(&self.gfx, backdrop, self.scale, Self::shadow(st))?;
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens };
        for s in self.bar.iter_mut().map(|b| &mut b.1).chain([&mut self.pop, &mut self.sheet, &mut self.menu, &mut self.tip, &mut self.cargo].into_iter().flatten()).chain(&mut self.sides) {
            s.redo(&cx, &self.style)?;
        }
        self.target = None;
        self.spread.clear();
        Ok(())
    }

    /// The apps have a different look.
    pub fn redo_apps(&mut self, st: &State, motion: Motion) -> Result<()> {
        self.spread.clear();
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens };
        match self.bar.iter_mut().find(|b| b.0 == Island::Apps) {
            Some((_, s)) => s.redo(&cx, &self.style),
            None => Ok(()),
        }
    }
    /// Islands have gone to other edges: they grow from there now, and glide there.
    pub fn turn(&mut self, st: &State, motion: Motion) -> Result<()> {
        self.spread.clear();
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens };
        for (i, s) in &mut self.bar {
            let at = rests(st.bar_on(self.m.id).edge_of(*i));
            if s.glass.anchor() != at {
                s.glass.set_anchor(at.0, at.1)?;
                s.redo(&cx, &self.style)?;
            }
        }
        Ok(())
    }
    /// Let the glass around the apps grow with them, and what is next to it make room.
    fn spread(&mut self, st: &State, motion: Motion) -> Result<()> {
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens };
        let Some((_, s)) = self.bar.iter().find(|b| b.0 == Island::Apps) else { return Ok(()) };
        let bar = st.bar_on(self.m.id);
        let edge = bar.edge_of(Island::Apps);
        let span = |r: Rect| if edge.upright() { (r.y, r.bottom()) } else { (r.x, r.right()) };
        let long = if edge.upright() { self.ctx.h } else { self.ctx.w };
        let mut near: Vec<(Island, (f32, f32))> = self.bar.iter().filter(|b| b.0 != Island::Apps && bar.edge_of(b.0) == edge).map(|b| (b.0, span(b.1.rect))).collect();
        near.sort_by(|a, b| a.1 .0.total_cmp(&b.1 .0));
        let own = span(s.rect);
        // Those standing close to one another go together, as far as the edge of the screen lets them.
        let (mut from, mut to, mut low, mut high) = (own.0, own.1, vec![], vec![]);
        for (i, r) in near.iter().rev().filter(|n| n.1 .1 <= own.0 + 1.0) {
            if from - r.1 > layout::GAP * 2.0 {
                break;
            }
            low.push(*i);
            from = r.0;
        }
        for (i, r) in near.iter().filter(|n| n.1 .0 >= own.1 - 1.0) {
            if r.0 - to > layout::GAP * 2.0 {
                break;
            }
            high.push(*i);
            to = r.1;
        }
        let key = format!("{:?} {:?} {:?} {low:?} {high:?} {from} {to} {}", s.ends(&cx), s.rect, edge, self.bar.len());
        if key == self.spread {
            return Ok(());
        }
        s.spread(&cx)?;
        let room = [(from - 2.0).max(0.0), (long - to - 2.0).max(0.0)].map(|r| r * self.scale);
        for (i, c) in &self.carriers {
            let side = if low.contains(i) { Some(false) } else { high.contains(i).then_some(true) };
            self.lens.push(&c.visual.cast()?, side, room[(side == Some(true)) as usize], edge.upright())?;
        }
        self.spread = key;
        Ok(())
    }
    pub fn guides(&self) -> Option<&Guides> {
        self.guides.as_ref().map(|g| &g.0)
    }
    /// Show where a dragged island or its size can snap to.
    pub fn guide(&mut self, st: &State, motion: Motion, to: Option<Guides>) -> Result<()> {
        let k = self.scale;
        let kids = |ticks: bool| if ticks { self.panels.Children() } else { self.bars.Children() };
        let same = matches!((&self.guides, &to), (Some((a, ..)), Some(b)) if a.marks == b.marks && a.ticks == b.ticks);
        if !same {
            if let Some((g, marks, on)) = self.guides.take() {
                marks.iter().try_for_each(|f| kids(g.ticks)?.Remove(&f.visual))?;
                on.iter().try_for_each(|f| self.panels.Children()?.Remove(&f.visual))?;
            }
        }
        let Some(to) = to else { return Ok(()) };
        let round = |r: Rect| r.w.min(r.h) / 2.0;
        if !same {
            let mut marks = vec![];
            for r in &to.marks {
                let r = px(*r, k);
                let (line, col) = if to.ticks { (0.0, st.pal.text.alpha(0.5)) } else { ((1.5 * k).round(), st.pal.accent.alpha(0.4)) };
                // Only as large as it has to be: there are many of them.
                let f = Frame::new(&self.gfx, (r.w, r.h), line, col)?;
                f.visual.SetOffset(windows_numerics::Vector3 { X: r.x, Y: r.y, Z: 0.0 })?;
                kids(to.ticks)?.InsertAtBottom(&f.visual)?;
                f.go(rect(0.0, 0.0, r.w, r.h), round(r), None, motion.popover())?;
                marks.push(f);
            }
            let size = (self.m.w as f32, self.m.h as f32);
            let accent = st.pal.accent;
            let on = if to.ticks { vec![(0.0, accent)] } else { vec![((2.0 * k).round(), accent), (0.0, accent.alpha(0.25))] };
            let on = on.into_iter().map(|(line, col)| Frame::new(&self.gfx, size, line, col)).collect::<Result<Vec<_>>>()?;
            for f in &on {
                // Above the marks and below what is open.
                match marks.last().filter(|_| to.ticks) {
                    Some(m) => self.panels.Children()?.InsertAbove(&f.visual, &m.visual)?,
                    None => self.panels.Children()?.InsertAtBottom(&f.visual)?,
                }
            }
            self.guides = Some((to.clone(), marks, on));
        }
        if let Some((g, _, on)) = &mut self.guides {
            for f in on.iter() {
                match to.on {
                    Some(r) => f.go(px(r, k), round(px(r, k)), motion.follow(), motion.popover())?,
                    None => f.hide(motion.popover())?,
                }
            }
            *g = to;
        }
        Ok(())
    }

    /// Keep maximised windows off the bar.
    pub fn reserve(&mut self, st: &State, on: bool) {
        if !on {
            self.forget_strip();
            return;
        }
        for edge in [Edge::Bottom, Edge::Top, Edge::Left, Edge::Right] {
            let size = (layout::reserved(st, self.m.id, edge) * self.scale).round() as i32;
            let at = self.strips.iter().position(|s| s.0 == edge);
            match (at, size) {
                (Some(i), 0) => self.drop_strip(i),
                (None, 0) => {}
                (Some(i), _) => self.strips[i].2.set(&self.m, edge, size),
                (None, _) => {
                    // Windows takes one strip from each window.
                    let Ok(h) = win::anchor() else { continue };
                    let s = Strip::new(h, win::STRIP);
                    s.set(&self.m, edge, size);
                    self.strips.push((edge, h, s));
                }
            }
        }
        self.strip_at = Some(Instant::now());
    }
    /// Re-apply the reserved strip if Explorer dropped it from this screen's work area.
    pub fn check_strip(&mut self, st: &State) {
        if self.strips.is_empty() || self.strip_at.is_some_and(|t| t.elapsed() < Duration::from_secs(1)) {
            return;
        }
        let height = |e| (layout::reserved(st, self.m.id, e) * self.scale).round() as i32;
        let gone = |w, e| smooth_platform::taskbar::strip_uncovered(w, &self.m, e, height(e));
        if smooth_platform::taskbar::work_area(self.m.id).is_some_and(|w| Edge::ALL.iter().any(|e| gone(w, *e))) {
            self.reserve(st, true);
        }
    }
    /// The parts of the monitor the islands need, down to the edge: `left, top, right, bottom`.
    pub fn areas(&self, st: &State) -> Vec<(i32, i32, i32, i32)> {
        let m = &self.m;
        let h = |e| Some(layout::strip(st, m.id, e)).filter(|h| *h > 0.0).map(|h| ((h + 4.0 - layout::MARGIN) * self.scale).round() as i32);
        let of = |e: &Edge| {
            let r = smooth_platform::taskbar::strip_rect(m, *e, h(*e)?);
            Some((r.left, r.top, r.right, r.bottom))
        };
        Edge::ALL.iter().filter_map(of).collect()
    }
    /// How far a point of the monitor is from the closest edge with islands.
    pub fn depth(&self, st: &State, x: i32, y: i32) -> i32 {
        let of = |e, d| if st.bar_on(self.m.id).uses(e, st.screen_name(self.m.id)) { d } else { i32::MAX };
        of(Edge::Bottom, self.m.h - y).min(of(Edge::Top, y)).min(of(Edge::Left, x)).min(of(Edge::Right, self.m.w - x))
    }
    fn drop_strip(&mut self, i: usize) {
        let (_, h, s) = self.strips.remove(i);
        // The strip is given back first.
        drop(s);
        win::destroy(h);
    }
    pub fn forget_strip(&mut self) {
        while !self.strips.is_empty() {
            self.drop_strip(0);
        }
        self.strip_at = None;
    }

    /// Bring everything on this screen in line with the state.
    pub fn refresh(&mut self, st: &State, motion: Motion, shown: &Shown, dirty: u32) -> Result<()> {
        let sh = self.gfx.shared.clone();
        let mine = |p: &Option<Panel>| p.clone().filter(|p| p.monitor == self.m.id);
        let sides: Vec<Panel> = shown.sides.iter().filter(|p| p.monitor == self.m.id).cloned().collect();
        let (panel, menu, tip) = (mine(&shown.panel), mine(&shown.menu), mine(&shown.picker).or_else(|| mine(&shown.tip)));
        let grown = panel.as_ref().and_then(|p| Some((grows_from(st, &p.what)?, views::size(st, &sh, self.ctx, &p.what))));
        let mut places = layout::islands(st, &sh, &mut self.ctx, grown);
        // Adding a pin changes the width of the whole bar. Keep the switches under the pointer.
        if matches!(panel.as_ref().map(|p| &p.what), Some(What::Quick(Quick::Tray))) {
            let old = self.surface(Slot::Bar(Island::Status)).filter(|s| s.what == What::Quick(Quick::Tray));
            if let (Some(old), Some((_, new))) = (old, places.iter().find(|p| p.0 == Island::Status)) {
                let upright = st.bar_on(self.m.id).edge_of(Island::Status).upright();
                let (dx, dy) = if upright { (0.0, old.rect.y - new.y) } else { (old.rect.x - new.x, 0.0) };
                places.retain_mut(|(i, r)| {
                    if st.bar_on(self.m.id).edge_of(*i) != st.bar_on(self.m.id).edge_of(Island::Status) {
                        return true;
                    }
                    r.x += dx;
                    r.y += dy;
                    let inside = if upright { r.y >= layout::MARGIN && r.bottom() <= self.ctx.h - layout::MARGIN } else { r.x >= layout::MARGIN && r.right() <= self.ctx.w - layout::MARGIN };
                    *i == Island::Status || inside
                });
            }
        }
        if self.alone && !st.bar_on(self.m.id).split() {
            if let Some(p) = places.iter_mut().find(|p| p.0 == Island::Pill) {
                if st.bar_on(self.m.id).edge.upright() {
                    p.1.y = ((self.ctx.h - p.1.h) / 2.0).round();
                } else {
                    p.1.x = ((self.ctx.w - p.1.w) / 2.0).round();
                }
            }
        }
        let mut pulled = None;
        if let Some(h) = shown.held {
            if let Some(p) = places.iter_mut().find(|p| p.0 == h.island) {
                let upright = st.bar_on(self.m.id).edge_of(h.island).upright();
                if h.out || !upright {
                    p.1.x = h.x - p.1.w / 2.0;
                }
                if h.out || upright {
                    p.1.y = h.y - p.1.h / 2.0;
                }
                if let Some(to) = self.guides().and_then(|g| g.on).filter(|_| !motion.reduced) {
                    let (by, sides) = tug(p.1, to);
                    p.1 = p.1.offset(by.0, by.1);
                    pulled = Some((h.island, sides.map(|v| v * self.scale)));
                }
            }
        }
        let anchor = rests;
        let ctx = self.ctx;
        let from = |p: &Option<Panel>| anchor(p.as_ref().map_or(st.bar_on(ctx.monitor).edge, |p| layout::side(st, ctx, p.from)));
        let edges = (from(&panel), from(&tip));
        if let Some(p) = &panel {
            self.pop_edge = layout::side(st, ctx, p.from);
        }
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens };
        let size = (self.m.w as f32, self.m.h as f32);
        let first = self.bar.is_empty();
        let unseen = std::mem::take(&mut self.unseen);

        let mut old = std::mem::take(&mut self.bar);
        for (i, r) in &places {
            let what = panel.as_ref().map(|p| &p.what).filter(|_| grown.is_some_and(|(owner, _)| owner == *i)).cloned().unwrap_or(What::Island(*i));
            match old.iter().position(|b| b.0 == *i) {
                Some(k) => {
                    let (_, mut s) = old.remove(k);
                    let held = shown.held.is_some_and(|h| h.island == *i);
                    let opens = matches!(s.what, What::Island(_)) && !matches!(what, What::Island(_));
                    // Growing swings a little, going back does not.
                    let spring = match panel {
                        _ if held || unseen => None,
                        None if r.w <= s.rect.w && r.h <= s.rect.h => motion.retreat(),
                        _ => motion.panel(),
                    };
                    s.update(&cx, &what, *r, dirty, spring)?;
                    // Let go, it wobbles back into shape.
                    s.glass.bulge(pulled.filter(|p| p.0 == *i).map_or([0.0; 5], |p| p.1), motion.bounce())?;
                    if opens || held {
                        s.glass.lift(0.0, motion.feedback())?;
                        // Panels lie above the other islands.
                        if let Some((_, c)) = self.carriers.iter().find(|c| c.0 == *i) {
                            self.bars.Children()?.Remove(&c.visual)?;
                            self.bars.Children()?.InsertAtTop(&c.visual)?;
                        }
                    }
                    if *i == Island::Start {
                        s.page.turn(&cx, panel.as_ref().is_some_and(|p| p.what == What::Start))?;
                    }
                    self.bar.push((*i, s));
                }
                None => {
                    let s = Surface::new(&cx, &self.style, size, &what, *r, anchor(st.bar_on(self.m.id).edge_of(*i)))?;
                    let c = Carrier::new(&self.gfx, &s.glass)?;
                    self.bars.Children()?.InsertAtTop(&c.visual)?;
                    if first || !self.side.shows(*i) {
                        c.stow()?;
                        s.glass.show()?;
                    } else {
                        s.glass.pop_in(px(*r, self.scale).center_point(), motion.popover())?;
                    }
                    self.carriers.push((*i, c));
                    self.bar.push((*i, s));
                }
            }
        }
        for (i, s) in old {
            s.glass.pop_out(motion.popover())?;
            let c = self.carriers.iter().position(|c| c.0 == i).map(|k| self.carriers.remove(k).1);
            self.leaving.push((s, c));
        }

        if first {
            self.carry(st, motion, None, |i| self.side.shows(i).then_some(true));
        }
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens };

        // What floats: at most one popover, one sheet, one menu, one tooltip.
        let floating = |p: &Option<Panel>, sheet: bool| p.clone().filter(|p| grown.is_none() && in_the_middle(&p.what) == sheet);
        let apps = places.iter().find(|i| i.0 == Island::Apps && st.cfg.bar.magnify).map(|i| i.1);
        let over = |p: &Panel| apps.is_some_and(|a| a.contains(p.from.cx(), p.from.cy()));
        let rect_of = |p: &Panel| {
            let s = views::size(st, &sh, cx.ctx, &p.what);
            match &p.what {
                w if in_the_middle(w) => layout::middle(cx.ctx, s),
                What::Menu(_) => layout::at(st, cx.ctx, p.from.x, p.from.y, s),
                What::Side(..) => layout::aside(st, cx.ctx, p.from, s),
                // Magnified apps reach above the bar.
                What::Tip(_) => layout::above(st, cx.ctx, p.from, s, if over(p) { views::bar::reach(st, cx.ctx.monitor) } else { 9.0 }),
                w if floats(st, w) => layout::popover(st, cx.ctx, p.from, s),
                What::Windows(_) if over(p) => layout::above(st, cx.ctx, p.from, s, views::bar::reach(st, cx.ctx.monitor).max(10.0)),
                _ => layout::above(st, cx.ctx, p.from, s, 10.0),
            }
        };
        let slots = [(&mut self.pop, floating(&panel, false), edges.0), (&mut self.sheet, floating(&panel, true), (0.5, 0.5)), (&mut self.menu, menu, (0.0, 0.0)), (&mut self.tip, tip, edges.1)];
        for (slot, want, anchor) in slots {
            match (slot.as_mut(), want) {
                (Some(s), Some(p)) => {
                    let r = rect_of(&p);
                    let jump = matches!(p.what, What::Menu(_)) && s.what != p.what;
                    // From one app to the next the pointer is waiting for the pictures.
                    let quick = s.what == p.what || matches!((&s.what, &p.what), (What::Windows(_), What::Windows(_)));
                    s.update(&cx, &p.what, r, dirty, if jump { None } else { motion.follow().filter(|_| quick).or(motion.panel()) })?;
                }
                (None, Some(p)) => {
                    let r = rect_of(&p);
                    let s = Surface::new(&cx, &self.style, size, &p.what, r, anchor)?;
                    self.panels.Children()?.InsertAtTop(&s.glass.root)?;
                    let at = match &p.what {
                        What::Menu(_) => (p.from.x, p.from.y),
                        _ if anchor == (0.5, 0.5) => (r.cx(), r.cy()),
                        _ if anchor.1 == 0.5 => (if anchor.0 == 1.0 { r.right() } else { r.x }, p.from.cy()),
                        _ => (p.from.cx(), if anchor.1 == 1.0 { r.bottom() } else { r.y }),
                    };
                    let time = if p.what == What::Switcher { motion.popover().mul_f32(0.6) } else { motion.popover() };
                    s.glass.pop_in((at.0 * self.scale, at.1 * self.scale), time)?;
                    *slot = Some(s);
                }
                (Some(_), None) => {
                    let s = slot.take().unwrap();
                    s.glass.pop_out(motion.popover().mul_f32(0.8))?;
                    self.leaving.push((s, None));
                }
                (None, None) => {}
            }
        }
        for (i, p) in sides.iter().enumerate() {
            let r = rect_of(p);
            match self.sides.get_mut(i) {
                // The next folder is at another line: it opens there instead of moving there.
                Some(s) => s.update(&cx, &p.what, r, dirty, None)?,
                None => {
                    let s = Surface::new(&cx, &self.style, size, &p.what, r, (0.0, 0.0))?;
                    self.panels.Children()?.InsertAtTop(&s.glass.root)?;
                    let x = if r.x < p.from.x { r.right() } else { r.x };
                    s.glass.pop_in((x * self.scale, p.from.cy() * self.scale), motion.popover().mul_f32(0.6))?;
                    self.sides.push(s);
                }
            }
        }
        for s in self.sides.drain(sides.len().min(self.sides.len())..) {
            s.glass.pop_out(motion.popover().mul_f32(0.6))?;
            self.leaving.push((s, None));
        }
        self.haul(st, motion, shown.cargo.as_ref(), dirty)?;
        if self.cargo.is_none() {
            self.pictures(motion);
        }
        self.spread(st, motion)?;
        self.mask(st);
        Ok(())
    }

    /// The picture of a carried window, if any of it is on this screen.
    fn card(&self, c: &Cargo) -> Option<Rect> {
        let (x, y) = self.point(c.at.0 - self.m.x, c.at.1 - self.m.y);
        let (w, h) = views::widgets::PREVIEW;
        let r = rect(x - c.grip.0, y - c.grip.1, w, h);
        (r.right() > 0.0 && r.x < self.ctx.w && r.bottom() > 0.0 && r.y < self.ctx.h).then_some(r)
    }
    pub fn concerns(&self, c: &Cargo) -> bool {
        c.to.is_some_and(|l| l.monitor == self.m.id) || self.card(c).is_some()
    }
    /// The pointer moves with a window, or without one again. Screens next to each other each show
    /// their part of the picture.
    pub fn haul(&mut self, st: &State, motion: Motion, cargo: Option<&Cargo>, dirty: u32) -> Result<()> {
        if cargo.is_none() && self.cargo.is_none() && self.target.is_none() {
            return Ok(());
        }
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens };
        let size = (self.m.w as f32, self.m.h as f32);
        let card = cargo.and_then(|c| Some((What::Carried(c.win), self.card(c)?)));
        match (self.cargo.as_mut(), &card) {
            (Some(s), Some((what, r))) => s.update(&cx, what, *r, dirty, None)?,
            (None, Some((what, r))) => {
                // At once: it takes the place of what the pointer was on.
                let s = Surface::new(&cx, &self.style, size, what, *r, (0.0, 0.0))?;
                self.panels.Children()?.InsertAtTop(&s.glass.root)?;
                s.glass.show()?;
                self.cargo = Some(s);
            }
            (Some(_), None) => {
                let s = self.cargo.take().unwrap();
                s.glass.pop_out(motion.popover())?;
                self.leaving.push((s, None));
                self.thumbs.clear();
                self.thumbs_for.clear();
            }
            (None, None) => {}
        }
        if self.cargo.is_some() {
            self.thumbs_at = None;
            self.thumbs_for.clear();
            let list = self.wanted_pictures();
            self.thumbs.show(&list, 9.0 * self.scale);
        }

        let k = self.scale;
        let to = cargo.and_then(|c| c.to).filter(|l| l.monitor == self.m.id).map(|l| l.seen.offset(-self.m.x as f32, -self.m.y as f32).inset(3.0 * k, 3.0 * k));
        match (to, &self.target) {
            (Some(to), t) => {
                if t.is_none() {
                    let accent = st.pal.accent;
                    let f = [Frame::new(&self.gfx, size, (2.0 * k).round(), accent)?, Frame::new(&self.gfx, size, 0.0, accent.alpha(0.12))?];
                    for f in &f {
                        self.panels.Children()?.InsertAtBottom(&f.visual)?;
                    }
                    self.target = Some(f);
                }
                for f in self.target.iter().flatten() {
                    // It opens out of the picture.
                    if let (None, Some((_, r))) = (f.at(), &card) {
                        f.go(px(*r, k), 15.0 * k, None, motion.popover())?;
                    }
                    f.go(to, 11.0 * k, motion.follow(), motion.popover())?;
                }
            }
            (None, Some(t)) => {
                for f in t {
                    f.hide(motion.popover())?;
                }
            }
            (None, None) => {}
        }
        Ok(())
    }
    /// The open popover and what is between it and the edge, on the desktop.
    pub fn nest(&self) -> Option<Rect> {
        let r = self.pop.as_ref()?.rect;
        let r = match self.pop_edge {
            Edge::Bottom => rect(r.x, r.y, r.w, self.ctx.h - r.y),
            Edge::Top => rect(r.x, 0.0, r.w, r.bottom()),
            Edge::Left => rect(0.0, r.y, r.right(), r.h),
            Edge::Right => rect(r.x, r.y, self.ctx.w - r.x, r.h),
        };
        Some(px(r, self.scale).offset(self.m.x as f32, self.m.y as f32))
    }
    /// Drop the thumbnail composition device after a display or graphics reset and refresh any open preview.
    pub fn recover_thumbs(&mut self) {
        self.thumbs.recover();
        self.thumbs_for.clear();
        let list = self.wanted_pictures();
        if list.is_empty() {
            self.thumbs_at = None;
        } else {
            self.thumbs_for = list;
            self.thumbs_at = Some(Instant::now());
        }
    }
    /// Rebuild thumbnails only when their composition device has been lost.
    pub fn check_thumbs(&mut self) {
        if !self.thumbs.healthy() {
            self.recover_thumbs();
        }
    }
    /// Live pictures of windows belong to the compositor, not to our glass, so they are placed by hand. They
    /// cannot travel with it: they go when it sets out, and come when it is there.
    fn pictures(&mut self, motion: Motion) {
        let list = self.wanted_pictures();
        let now = Instant::now();
        let there = self.pop.as_ref().map_or(Duration::ZERO, |s| s.glass.left(now));
        let delay = if self.sheet.is_some() { motion.content_out() / 2 } else { motion.popover().max(there) };
        match plan_thumbs(&list, self.thumbs.shows(&list), self.thumbs_at, &self.thumbs_for, now, delay) {
            ThumbPlan::Clear => {
                self.thumbs.clear();
                self.thumbs_at = None;
                self.thumbs_for.clear();
            }
            ThumbPlan::Shown => {
                self.thumbs_at = None;
                self.thumbs_for.clear();
            }
            ThumbPlan::Keep => {}
            ThumbPlan::Wait(at) => {
                if !self.thumbs.any(&list) {
                    // The windows of another app, whose panel this was a moment ago.
                    self.thumbs.clear();
                }
                self.thumbs_for = list;
                self.thumbs_at = Some(at);
            }
        }
    }
    fn wanted_pictures(&self) -> Vec<(isize, Rect)> {
        let k = self.scale;
        [&self.sheet, &self.pop, &self.cargo].into_iter().flatten().flat_map(|s| s.page.out.thumbs.iter().map(move |(h, r)| (*h, px(r.offset(s.rect.x, s.rect.y), k)))).collect()
    }

    /// Take clicks exactly where there is glass.
    fn mask(&mut self, st: &State) {
        let k = self.scale;
        let mut v: Vec<_> = vec![];
        if self.side != Side::Here && !self.kept_off {
            // A thread at the edge brings the bar back.
            let strip = (2.0 * k).round().max(2.0) as i32;
            let (w, h) = (self.m.w, self.m.h);
            for (e, r) in [(Edge::Bottom, (0, h - strip, w, h, 0)), (Edge::Top, (0, 0, w, strip, 0)), (Edge::Left, (0, 0, strip, h, 0)), (Edge::Right, (w - strip, 0, w, h, 0))] {
                if st.bar_on(self.m.id).uses(e, st.screen_name(self.m.id)) {
                    v.push(r);
                }
            }
        }
        let resting: Vec<Rect> = self.bar.iter().filter(|b| self.side.shows(b.0) && matches!(b.1.what, What::Island(_))).map(|b| self.to_the_edge(st, b.0, b.1.rect)).collect();
        for r in resting {
            let r = px(r, k);
            v.push((r.x as i32, r.y as i32, r.right() as i32, r.bottom() as i32, 0));
        }
        for s in self.bar.iter().filter(|b| self.side.shows(b.0)).map(|b| &b.1).chain([&self.pop, &self.sheet, &self.menu].into_iter().flatten()).chain(&self.sides) {
            let r = px(s.rect, k);
            v.push((r.x as i32, r.y as i32, r.right() as i32, r.bottom() as i32, (views::radius(st, self.m.id, &s.what, s.rect.h) * k) as i32));
        }
        if v != self.region {
            let bounds = smooth_core::layout::input_bounds(&v, self.m.w, self.m.h);
            if bounds != self.input_bounds {
                win::place(self.input, self.m.x + bounds.0, self.m.y + bounds.1, bounds.2, bounds.3);
                self.input_bounds = bounds;
            }
            win::region(self.input, (bounds.0, bounds.1), &v);
            self.region = v;
        }
    }

    /// The part between the middle of an island and the edge of the screen. It belongs to the island
    /// too: the edge is easy to hit, and the pointer is there when it has called the bar. Start and the button
    /// for the desktop have all of their corners.
    fn to_the_edge(&self, st: &State, i: Island, r: Rect) -> Rect {
        let corner = i == Island::ShowDesktop && r.right() > self.ctx.w - layout::MARGIN - 1.0;
        let r = if corner {
            rect(r.x, r.y, self.ctx.w - r.x, r.h)
        } else if i == Island::Start && r.x < layout::MARGIN + 1.0 {
            rect(0.0, r.y, r.right(), r.h)
        } else {
            r
        };
        match st.bar_on(self.m.id).edge_of(i) {
            Edge::Bottom => rect(r.x, r.cy(), r.w, self.ctx.h - r.cy()),
            Edge::Top => rect(r.x, 0.0, r.w, r.cy()),
            Edge::Left => rect(0.0, r.y, r.cx(), r.h),
            Edge::Right => rect(r.cx(), r.y, self.ctx.w - r.cx(), r.h),
        }
    }

    /// The places whose list changed under its chrome since anyone asked.
    pub fn swapped(&mut self) -> Vec<Slot> {
        let mut out = vec![];
        for (i, s) in &mut self.bar {
            if std::mem::take(&mut s.swapped) {
                out.push(Slot::Bar(*i));
            }
        }
        for (slot, s) in [(Slot::Pop, &mut self.pop), (Slot::Sheet, &mut self.sheet), (Slot::Menu, &mut self.menu)] {
            if let Some(s) = s {
                if std::mem::take(&mut s.swapped) {
                    out.push(slot);
                }
            }
        }
        for (i, s) in self.sides.iter_mut().enumerate() {
            if std::mem::take(&mut s.swapped) {
                out.push(Slot::Side(i as u8));
            }
        }
        for s in [&mut self.tip, &mut self.cargo].into_iter().flatten() {
            s.swapped = false;
        }
        out
    }
    pub fn surface(&self, s: Slot) -> Option<&Surface> {
        match s {
            Slot::Menu => self.menu.as_ref(),
            Slot::Side(i) => self.sides.get(i as usize),
            Slot::Sheet => self.sheet.as_ref(),
            Slot::Pop => self.pop.as_ref(),
            Slot::Bar(i) => self.bar.iter().find(|b| b.0 == i).map(|b| &b.1),
        }
    }
    /// Do something to a surface that may paint.
    pub fn with<R>(&mut self, st: &State, motion: Motion, s: Slot, f: impl FnOnce(&Cx, &mut Surface) -> R) -> Option<R> {
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens };
        let surface = match s {
            Slot::Menu => self.menu.as_mut(),
            Slot::Side(i) => self.sides.get_mut(i as usize),
            Slot::Sheet => self.sheet.as_mut(),
            Slot::Pop => self.pop.as_mut(),
            Slot::Bar(i) => self.bar.iter_mut().find(|b| b.0 == i).map(|b| &mut b.1),
        }?;
        Some(f(&cx, surface))
    }
    /// What is at a point, from the top layer down.
    pub fn hit(&self, st: &State, x: f32, y: f32) -> Option<(Slot, Option<Place>)> {
        let mut slots = vec![Slot::Menu];
        slots.extend((0..self.sides.len() as u8).rev().map(Slot::Side));
        slots.extend([Slot::Sheet, Slot::Pop]);
        // An open panel covers its neighbours.
        let (open, rest): (Vec<_>, Vec<_>) = self.bar.iter().filter(|b| self.side.shows(b.0)).partition(|b| !matches!(b.1.what, What::Island(_)));
        slots.extend(open.into_iter().chain(rest).map(|b| Slot::Bar(b.0)));
        slots.into_iter().find_map(|s| {
            let f = self.surface(s)?;
            let below = || {
                let What::Island(i) = f.what else { return None };
                self.to_the_edge(st, i, f.rect).contains(x, y).then(|| ((x - f.rect.x).min(f.rect.w - 1.0), f.rect.h / 2.0))
            };
            let (lx, ly) = f.local(x, y).or_else(below)?;
            Some((s, f.page.hit(lx, ly)))
        })
    }
    pub fn spot(&self, s: Slot, p: Place) -> Option<(&Spot, Rect)> {
        let f = self.surface(s)?;
        Some((f.page.spot(p)?, f.page.place(p)?.offset(f.rect.x, f.rect.y)))
    }
    pub fn island(&self, i: Island) -> Option<Rect> {
        self.bar.iter().find(|b| b.0 == i).map(|b| b.1.rect)
    }

    /// How far along the apps a point is.
    fn over_apps(&self, st: &State, (x, y): (f32, f32)) -> f32 {
        let r = self.island(Island::Apps).unwrap_or(rect(0.0, 0.0, 0.0, 0.0));
        if st.bar_on(self.m.id).edge_of(Island::Apps).upright() {
            y - r.y
        } else {
            x - r.x
        }
    }
    /// The pointer is over the apps, at a point in units of the interface, or no longer there.
    pub fn magnify(&self, st: &State, x: Option<(f32, f32)>, motion: Motion) {
        let _ = match x {
            Some(at) => self.lens.follow(self.over_apps(st, at) * self.scale),
            None => Ok(()),
        }
        .and_then(|_| self.lens.strength(x.is_some() as u8 as f32, motion.popover()));
    }
    pub fn lens_to(&self, st: &State, at: (f32, f32)) {
        let _ = self.lens.follow(self.over_apps(st, at) * self.scale);
    }

    pub fn levels(&self, v: &[f32; 5], time: Duration) {
        for (_, s) in &self.bar {
            s.page.levels(v, time);
        }
    }
    pub fn has_wave(&self) -> bool {
        self.bar.iter().any(|b| self.side.shows(b.0) && b.1.page.has_wave())
    }

    /// Send islands over the edge (`false`) or bring them back (`true`), in a wave that starts at
    /// `from`, a place along the bar, or ends there. Returns how long the last one is on its way.
    fn carry(&self, st: &State, motion: Motion, from: Option<f32>, which: impl Fn(Island) -> Option<bool>) -> Duration {
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens };
        let x = from.unwrap_or(self.ctx.w / 2.0);
        // The pill alone comes out from below itself.
        let far = |r: Rect| if self.alone { 0.0 } else { (r.x - x).max(x - r.right()).max(0.0) };
        let list: Vec<_> = self.bar.iter().filter_map(|(i, s)| Some((*i, s, &self.carriers.iter().find(|c| c.0 == *i)?.1, which(*i)?))).collect();
        let (first, last) = list.iter().map(|l| far(l.1.rect)).fold((f32::MAX, 0.0f32), |a, f| (a.0.min(f), a.1.max(f)));
        let mut longest = Duration::ZERO;
        for (i, s, c, on) in list {
            let f = far(s.rect);
            let (dx, dy) = match st.bar_on(self.m.id).edge_of(i) {
                Edge::Bottom => (0.0, 76.0),
                Edge::Top => (0.0, -76.0),
                Edge::Left => (-90.0, 0.0),
                Edge::Right => (90.0, 0.0),
            };
            let (dx, dy) = (dx * self.scale, dy * self.scale);
            // Gathered under the pointer, from where they spread out.
            let pull = if self.alone || dx != 0.0 { 0.0 } else { ((x - s.rect.cx()) * 0.24).clamp(-150.0, 150.0) * self.scale };
            let _ = if on {
                let after = motion.wave(f - first);
                if i == Island::Apps {
                    let _ = s.page.emerge(&cx, x - s.rect.x, after);
                }
                // What grows from less swings further, so the place of the pointer stands out.
                let near = (1.0 - f / 600.0).max(0.0);
                c.enter(Away { x: pull + dx, y: dy, scale: 0.66 - 0.36 * near }, motion.emerge(near), after, motion.content_out())
            } else {
                // The furthest go first, the last one is where the pointer was.
                let after = motion.wave((last - f) * 0.4);
                longest = longest.max(after);
                c.leave(Away { x: pull * 0.6 + dx, y: dy, scale: 0.72 }, motion.sink(), after, motion.popover())
            };
        }
        longest + motion.popover()
    }

    /// Step aside, or come back. `from`: where along the bar the pointer is, if it is on this screen.
    pub fn step_aside(&mut self, st: &State, motion: Motion, side: Side, from: Option<f32>) {
        let was = std::mem::replace(&mut self.side, side);
        if was == side {
            return;
        }
        if side.shows(Island::Pill) {
            let alone = side == Side::Pill;
            self.unseen |= !was.shows(Island::Pill) && self.alone != alone;
            self.alone = alone;
        }
        let time = self.carry(st, motion, from, |i| Some(side.shows(i)).filter(|on| *on != was.shows(i)));
        if side == Side::Gone {
            // Gone from the screen altogether, so the system can hand it to the video or the game.
            self.hide_at = Some(Instant::now() + time + Duration::from_millis(60));
            if !self.kept_off {
                win::raise(self.input);
            }
        } else if was == Side::Gone {
            self.wake();
        }
        self.mask(st);
    }
    fn wake(&mut self) {
        self.hide_at = None;
        win::visible(self.show, true);
        win::raise(self.show);
        win::raise(self.input);
    }
    /// Leave the edge to what is full screen: neither the pointer nor clicks end up with us there.
    pub fn keep_off(&mut self, st: &State, on: bool) {
        if std::mem::replace(&mut self.kept_off, on) != on {
            self.mask(st);
        }
    }
    /// The pointer touches the edge where the bar is hidden: answer at once.
    pub fn touched(&mut self, motion: Motion, (x, y): (f32, f32)) {
        let time = motion.bloom();
        if time.is_zero() || self.side == Side::Here {
            return;
        }
        if self.side == Side::Gone {
            self.wake();
            self.hide_at = Some(Instant::now() + time);
        }
        let _ = self.touch.at(x * self.scale, y * self.scale, time);
    }
    /// An island rises to meet the pointer.
    pub fn lift(&self, st: &State, i: Island, up: bool, motion: Motion) {
        let Some(s) = self.surface(Slot::Bar(i)).filter(|s| i != Island::Apps && (!up || matches!(s.what, What::Island(_)))) else { return };
        if st.bar_on(self.m.id).edge_of(i).upright() {
            return;
        }
        let dy = if st.bar_on(self.m.id).edge_of(i) == Edge::Bottom { -3.0 } else { 3.0 } * self.scale;
        let _ = s.glass.lift(if up && !motion.reduced { dy.round() } else { 0.0 }, motion.follow());
    }
    /// Would something of this size show here, with the pointer there on the desktop?
    pub fn touches(&self, (w, h): (f32, f32), at: (i32, i32)) -> bool {
        // As it leans, it takes a little more.
        let (x, y, r) = (at.0 - self.m.x, at.1 - self.m.y, (w.max(h) * self.scale) as i32 + 40);
        x > -r && x < self.m.w + r && y > -r && y < self.m.h + r
    }
    /// Something of the stash hangs on the pointer. Screens next to each other show their part of it.
    pub fn hold(&mut self, motion: Motion, b: &Bitmap, size: (f32, f32), at: (i32, i32), lean: f32) -> Result<()> {
        let k = self.scale;
        if self.held.is_none() {
            if !self.touches(size, at) {
                return Ok(());
            }
            let (w, h) = ((size.0 * k).round(), (size.1 * k).round());
            // By its lower part, so that the place it goes to can be seen.
            let v = Held::new(&self.gfx, b, (w, h), (w / 2.0, h * 0.86), k, motion.follow())?;
            self.panels.Children()?.InsertAtTop(&v.root)?;
            self.held = Some(v);
            // Over windows that stay on top as well.
            self.raise();
        }
        let v = self.held.as_ref().unwrap();
        v.at((at.0 - self.m.x) as f32, (at.1 - self.m.y) as f32)?;
        v.lean(lean, motion.swing())
    }
    /// The button is up. What was held goes into the program below, or is gone at once.
    pub fn let_go(&mut self, motion: Motion, gently: bool) {
        let Some(v) = self.held.take() else { return };
        let time = if gently { motion.popover() } else { Duration::ZERO };
        if !time.is_zero() {
            let _ = v.leave(motion.retreat(), time);
        }
        self.fading_drags.push((v.root, Instant::now() + time));
    }
    pub fn end_flight(&mut self) -> bool {
        let Some(v) = self.shot_flight.take() else { return false };
        let _ = self.panels.Children().and_then(|c| c.Remove(&v));
        true
    }
    /// The picture of a screenshot flies from the pointer into the pill. Says when it is there; `None`
    /// if it cannot go.
    pub fn fly(&mut self, st: &State, motion: Motion, f: &Flight) -> Option<Duration> {
        if st.pill() != Pill::Shot {
            return None;
        }
        let (b, at) = (&f.picture, f.at);
        let time = motion.flight();
        let k = self.scale;
        let pill = self.surface(Slot::Bar(Island::Pill)).filter(|s| !time.is_zero() && self.side.shows(Island::Pill) && matches!(s.what, What::Island(_)))?.rect;
        let to = px(views::bar::shot_place(st)?.offset(pill.x, pill.y), k);
        // As large as the pointer can hold, and all of it on the screen.
        let w = (f.width * k).min(self.m.w as f32 / 3.0);
        let h = w * to.h / to.w;
        let on = |at: i32, size: f32, all: i32| (at as f32 - size / 2.0).clamp(12.0 * k, (all as f32 - size - 12.0 * k).max(12.0 * k));
        let from = rect(on(at.0 - self.m.x, w, self.m.w), on(at.1 - self.m.y, h, self.m.h), w, h);
        let v = smooth_compose::play::fly(&self.gfx, b, k, from, to, views::bar::SHOT_ROUND * k, f.fresh, time).ok()?;
        self.panels.Children().and_then(|c| c.InsertAtTop(&v)).ok()?;
        self.shot_flight = Some(v);
        Some(time)
    }
    /// Something has landed in an island: it gives way for a moment.
    pub fn land(&self, i: Island, motion: Motion) {
        if let Some(s) = self.surface(Slot::Bar(i)).filter(|_| !motion.reduced && self.side.shows(i)) {
            let _ = s.glass.press(true, None).and_then(|_| s.glass.press(false, motion.bounce()));
        }
    }
    /// For games: not even the thread at the edge stays.
    pub fn vanish(&self, gone: bool) {
        win::visible(self.input, !gone);
    }

    /// Finish what was scheduled. Returns when to look again.
    pub fn tick(&mut self, now: Instant) -> Option<Instant> {
        let mut next: Option<Instant> = None;
        let mut soon = |t: Option<Instant>| {
            if let Some(t) = t {
                next = Some(next.map_or(t, |n| n.min(t)));
            }
        };
        for s in self.bar.iter_mut().map(|b| &mut b.1).chain([&mut self.pop, &mut self.sheet, &mut self.menu, &mut self.tip, &mut self.cargo].into_iter().flatten()).chain(&mut self.sides) {
            soon(s.tick(now));
        }
        self.leaving.retain_mut(|(s, c)| {
            let t = s.tick(now);
            soon(t);
            // A surface on its way out lives until its glass is hidden.
            let keep = s.glass.leaving();
            if !keep {
                let _ = match c {
                    Some(c) => self.bars.Children().and_then(|k| k.Remove(&c.visual)),
                    None => self.panels.Children().and_then(|k| k.Remove(&s.glass.root)),
                };
            }
            keep
        });
        if self.thumbs_at.is_some_and(|t| now >= t) {
            self.thumbs_at = None;
            self.thumbs_for.clear();
            let list = self.wanted_pictures();
            self.thumbs.show(&list, 9.0 * self.scale);
        }
        soon(self.thumbs_at);
        let panels = &self.panels;
        self.fading_drags.retain(|(v, t)| {
            if now >= *t {
                let _ = panels.Children().and_then(|c| c.Remove(v));
            }
            now < *t
        });
        soon(self.fading_drags.iter().map(|f| f.1).min());
        if self.hide_at.is_some_and(|t| now >= t) {
            self.hide_at = None;
            win::visible(self.show, false);
        }
        soon(self.hide_at);
        next
    }
    pub fn raise(&self) {
        if self.side != Side::Gone {
            win::raise(self.show);
            win::raise(self.input);
        } else if !self.kept_off {
            win::raise(self.input);
        }
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        self.thumbs.clear();
        self.forget_strip();
        crate::uia::forget(self.input);
        crate::drop::refuse(self.input);
        win::destroy(self.input);
        win::destroy(self.show);
    }
}

#[derive(Debug, PartialEq)]
enum ThumbPlan {
    Clear,
    Shown,
    Keep,
    Wait(Instant),
}

/// Decide whether live window previews need a new reveal timer. Repeated refreshes while a popover
/// is still opening must keep the first deadline instead of pushing it forward indefinitely.
fn plan_thumbs(list: &[(isize, Rect)], shown: bool, pending_at: Option<Instant>, pending_for: &[(isize, Rect)], now: Instant, delay: Duration) -> ThumbPlan {
    if list.is_empty() {
        return ThumbPlan::Clear;
    }
    if shown {
        return ThumbPlan::Shown;
    }
    if pending_at.is_some() && pending_for == list {
        return ThumbPlan::Keep;
    }
    ThumbPlan::Wait(now + delay)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_place_pulls_at_an_island() {
        let (r, to) = (rect(500.0, 500.0, 120.0, 40.0), |x: f32| rect(500.0 + x, 500.0, 120.0, 40.0));
        assert_eq!(tug(r, to(400.0)), ((0.0, 0.0), [0.0; 5].map(|v: f32| -v).map(f32::abs)), "too far away");
        let (by, [left, right, ..]) = tug(r, to(100.0));
        assert!(by.0 > 0.0 && by.0 < 100.0 && by.1 == 0.0);
        assert!(right > 0.0 && left > 0.0, "it is longer than before: {left} {right}");
        assert!(by.0 + right > by.0 - left, "and reaches towards the place");
        let (_, sides) = tug(r, r);
        assert!(sides.iter().all(|s| s.abs() < 0.01), "at rest once it is there: {sides:?}");
        // From a row into a column it becomes narrower and taller.
        let (_, [l, r2, t, b, _]) = tug(r, rect(532.0, 460.0, 56.0, 120.0));
        assert!(l < 0.0 && r2 < 0.0 && t > 0.0 && b > 0.0);
    }
    #[test]
    fn refreshes_do_not_starve_pending_window_previews() {
        let t0 = Instant::now();
        let delay = Duration::from_millis(180);
        let a = [(1, rect(10.0, 20.0, 160.0, 90.0))];
        let b = [(2, rect(10.0, 20.0, 160.0, 90.0))];

        assert_eq!(plan_thumbs(&a, false, None, &[], t0, delay), ThumbPlan::Wait(t0 + delay));
        // Another refresh arrives before the reveal deadline: keep the original deadline.
        assert_eq!(plan_thumbs(&a, false, Some(t0 + delay), &a, t0 + Duration::from_millis(80), delay), ThumbPlan::Keep);
        // Once shown on a healthy device, no extra timer is armed.
        assert_eq!(plan_thumbs(&a, true, None, &[], t0 + delay, delay), ThumbPlan::Shown);
        // Switching to another app reschedules for the new target.
        assert_eq!(plan_thumbs(&b, false, Some(t0 + delay), &a, t0 + Duration::from_millis(100), delay), ThumbPlan::Wait(t0 + Duration::from_millis(100) + delay));
        // If the preview device is lost (`shown == false`), a refresh schedules recovery immediately.
        assert_eq!(plan_thumbs(&a, false, None, &[], t0 + Duration::from_secs(5), delay), ThumbPlan::Wait(t0 + Duration::from_secs(5) + delay));
        assert_eq!(plan_thumbs(&[], false, Some(t0 + delay), &a, t0, delay), ThumbPlan::Clear);
    }
    #[test]
    fn floating_panels_leave_their_islands_in_place() {
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None };
        let mut st = State::new(Default::default(), look);
        for floating in [false, true, false] {
            st.cfg.bar.floating_panels = floating;
            st.cfg.bar.start_menu = StartMenu::Classic;
            assert_eq!(grows_from(&st, &What::Start), None);
            st.cfg.bar.start_menu = StartMenu::Tiles;
            for what in [What::Start, What::Home, What::Clips, What::Code, What::Shot, What::Update] {
                assert_eq!(grows_from(&st, &what), (!floating).then_some(Island::Pill));
            }
            assert_eq!(grows_from(&st, &What::Quick(Quick::Main)), (!floating).then_some(Island::Status));
            assert_eq!(grows_from(&st, &What::Widget(Island::Github)), None);
        }
    }
    #[test]
    fn the_bar_leaves_only_when_nobody_needs_it() {
        let away = Scene { away: true, ..Default::default() };
        assert_eq!(Side::of(Scene { news: true, middle: true, ..Default::default() }), Side::Here);
        assert_eq!(Side::of(away), Side::Gone);
        assert_eq!(Side::of(Scene { revealed: true, ..away }), Side::Here);
        assert_eq!(Side::of(Scene { used: true, news: true, ..away }), Side::Here);
        assert_eq!(Side::of(Scene { news: true, middle: true, ..away }), Side::Pill);
        assert_eq!(Side::of(Scene { middle: true, ..away }), Side::Panel);
        assert!(Side::Pill.shows(Island::Pill) && !Side::Pill.shows(Island::Apps));
    }
}
