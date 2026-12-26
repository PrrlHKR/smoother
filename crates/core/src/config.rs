//! Settings. One TOML file; anything missing or wrong falls back to its default.
use crate::color::Color;
use crate::feeds::Town;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

macro_rules! choice {
    ($(#[$m:meta])* $n:ident { $($v:ident),+ }) => {
        $(#[$m])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
        #[serde(rename_all = "kebab-case")]
        pub enum $n { #[default] $($v),+ }
        impl $n { pub const ALL: &'static [$n] = &[$($n::$v),+]; }
    };
}

choice!(Edge { Bottom, Top, Left, Right });
choice!(
    /// Where the islands stand along the bar. `Spread`: from one side to the other, with the same space between all.
    Align { Center, Left, Right, Spread }
);
choice!(
    /// Which open apps the bar of a screen shows, when there is one on every screen. `MainAndOwn`: all of them on the
    /// main one, elsewhere those with a window there. `Own`: on each those with a window there; pins stay on the main one.
    AppsOn { Everywhere, MainAndOwn, Own }
);
choice!(
    /// What the button for Start looks like: a ball of glass as in Windows 7, or the mark of Smooth.
    StartButton { Orb, Mark }
);
choice!(
    /// `Classic`: programs on the left, places on the right, over the button. `Tiles`: search and tiles in the pill.
    StartMenu { Classic, Tiles }
);
choice!(
    /// How the apps are shown: on an island like the others, or as a dock. `Shelf`: larger, standing on a shelf of glass that
    /// mirrors them. `Modern`: larger, on a flat plate.
    Dock { Island, Shelf, Modern }
);
choice!(
    /// A place of its own for an island: an edge, and where along it.
    Spot { Bottom, BottomLeft, BottomRight, Top, TopLeft, TopRight, Left, LeftTop, LeftBottom, Right, RightTop, RightBottom }
);
impl Edge {
    /// Whether what is there stands in a column.
    pub fn upright(self) -> bool {
        matches!(self, Edge::Left | Edge::Right)
    }
}
impl Spot {
    pub fn new(edge: Edge, along: Align) -> Spot {
        match (edge, along) {
            (Edge::Bottom, Align::Left) => Spot::BottomLeft,
            (Edge::Bottom, Align::Right) => Spot::BottomRight,
            (Edge::Bottom, _) => Spot::Bottom,
            (Edge::Top, Align::Left) => Spot::TopLeft,
            (Edge::Top, Align::Right) => Spot::TopRight,
            (Edge::Top, _) => Spot::Top,
            (Edge::Left, Align::Left) => Spot::LeftTop,
            (Edge::Left, Align::Right) => Spot::LeftBottom,
            (Edge::Left, _) => Spot::Left,
            (Edge::Right, Align::Left) => Spot::RightTop,
            (Edge::Right, Align::Right) => Spot::RightBottom,
            (Edge::Right, _) => Spot::Right,
        }
    }
    pub fn edge(self) -> Edge {
        match self {
            Spot::Bottom | Spot::BottomLeft | Spot::BottomRight => Edge::Bottom,
            Spot::Top | Spot::TopLeft | Spot::TopRight => Edge::Top,
            Spot::Left | Spot::LeftTop | Spot::LeftBottom => Edge::Left,
            Spot::Right | Spot::RightTop | Spot::RightBottom => Edge::Right,
        }
    }
    /// From left to right, or from the top down.
    pub fn along(self) -> Align {
        match self {
            Spot::Bottom | Spot::Top | Spot::Left | Spot::Right => Align::Center,
            Spot::BottomLeft | Spot::TopLeft | Spot::LeftTop | Spot::RightTop => Align::Left,
            Spot::BottomRight | Spot::TopRight | Spot::LeftBottom | Spot::RightBottom => Align::Right,
        }
    }
}
/// Ready-made arrangements. Each is a start: islands can be dragged from there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    /// All islands side by side at one edge.
    Row,
    /// The dock in the middle, what is measured above it, the clock in the upper corner, the pill in the lower one.
    Monitors,
    /// The dock in the middle, the pill above it, the clock in the lower corner. Nothing is measured.
    Greeting,
}
choice!(
    /// When the bar leaves by itself.
    Hide { Never, Covered, Always }
);
choice!(
    /// Which limit of an account stands for all of them.
    Number { Fullest, Session, Week }
);
choice!(
    /// What the numbers and rings of the AI limits stand for.
    Count { Left, Used }
);
choice!(
    /// How much of the AI limits the bar shows: only rings, one inside the other, or also words.
    Detail { Rings, Numbers, Names }
);
choice!(
    /// Which news of the agents in T3 Code the pill tells: none, only when one cannot go on alone, or also when one is done.
    Agents { Off, Needed, All }
);
choice!(
    /// Where an AI account is shown.
    Seat { Bar, Panel, Hidden }
);
choice!(
    /// What the disk island tells: the space that is left, or how busy the drive is.
    DiskShows { Free, Activity }
);
choice!(
    /// How much an island tells.
    Amount { Full, Medium, Small }
);
choice!(Glass { Live, Wallpaper, Solid });
choice!(Theme { Dark, Light, Auto });
choice!(MotionStyle { Springy, Calm });
choice!(MotionSpeed { Normal, Relaxed, Snappy });
choice!(Clock { Auto, H24, H12 });
choice!(Units { Celsius, Fahrenheit });
choice!(Size { Normal, Small, Large, Larger });
choice!(Engine { Google, DuckDuckGo, Bing, Brave });

impl Size {
    pub fn factor(self) -> f32 {
        match self {
            Size::Small => 0.88,
            Size::Normal => 1.0,
            Size::Large => 1.14,
            Size::Larger => 1.3,
        }
    }
}

impl Engine {
    pub fn url(self, q: &str) -> String {
        let base = match self {
            Engine::Google => "https://www.google.com/search?q=",
            Engine::DuckDuckGo => "https://duckduckgo.com/?q=",
            Engine::Bing => "https://www.bing.com/search?q=",
            Engine::Brave => "https://search.brave.com/search?q=",
        };
        format!("{base}{}", crate::search::encode(q))
    }
    pub fn name(self) -> &'static str {
        match self {
            Engine::Google => "Google",
            Engine::DuckDuckGo => "DuckDuckGo",
            Engine::Bing => "Bing",
            Engine::Brave => "Brave",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Island {
    Status,
    Pill,
    Apps,
    Memory,
    Cpu,
    Disk,
    Network,
    Ai,
    Github,
    ScreenTime,
    Wallpaper,
    Tray,
    ShowDesktop,
    Start,
}

impl Island {
    pub const ALL: &'static [Island] = &[
        Island::Status,
        Island::Pill,
        Island::Apps,
        Island::Memory,
        Island::Cpu,
        Island::Disk,
        Island::Network,
        Island::Ai,
        Island::Github,
        Island::ScreenTime,
        Island::Wallpaper,
        Island::Tray,
        Island::ShowDesktop,
        Island::Start,
    ];
    /// Start, the pill and the apps are the bar itself; the rest can be switched off.
    pub fn fixed(self) -> bool {
        matches!(self, Island::Start | Island::Pill | Island::Apps | Island::Status)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub general: General,
    pub look: Look,
    pub bar: Bar,
    pub home: Home,
    pub weather: WeatherCfg,
    pub search: SearchCfg,
    pub alerts: Alerts,
    pub games: Games,
    pub feeds: Feeds,
    pub ai: Ai,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct General {
    /// `auto`, or the code of one of the languages in `i18n`.
    pub language: String,
    pub name: String,
    pub size: Size,
    pub replace_taskbar: bool,
    pub win_key: bool,
    pub alt_tab: bool,
    pub media_keys: bool,
    /// Win+V opens our list of copied things.
    pub clips_key: bool,
    pub clock: Clock,
    pub week_starts_monday: bool,
    pub welcomed: bool,
    /// Ask GitHub for new versions.
    pub updates: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    pub theme: Theme,
    pub glass: Glass,
    /// 0.3 (clear) – 0.95 (nearly solid).
    pub tint: f32,
    /// `#rrggbb`; empty follows the wallpaper.
    pub accent: String,
    pub font: String,
    pub style: MotionStyle,
    pub speed: MotionSpeed,
    pub marquee: bool,
    pub album_colour: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Bar {
    pub edge: Edge,
    pub align: Align,
    pub start_button: StartButton,
    pub start_menu: StartMenu,
    /// Whether folders in the classic menu open to the side, and whether "All programs" does.
    pub start_sides: bool,
    pub programs_aside: bool,
    pub order: Vec<Island>,
    /// Islands of `order` that some screens go without, by the names Windows has for the screens.
    pub off: BTreeMap<String, Vec<Island>>,
    /// Islands with a place of their own. The others stay together at `edge`.
    pub spots: BTreeMap<Island, Spot>,
    /// Screens with a set of their own, by the names Windows has for them. The others share the one above.
    pub own: BTreeMap<String, Own>,
    pub all_screens: bool,
    /// Only with a bar on every screen.
    pub apps_on: AppsOn,
    /// Open panels beside the bar without moving its islands.
    pub floating_panels: bool,
    pub hide: Hide,
    /// Only while the bar never hides.
    pub reserve_space: bool,
    /// Between maximized windows and the islands at each edge, in device-independent pixels. Less than 0: under them.
    pub gaps: BTreeMap<Edge, f32>,
    /// App icon size in device-independent pixels.
    pub icon_size: f32,
    pub magnify: bool,
    /// How strongly: 1 is the usual.
    pub magnification: f32,
    pub dock: Dock,
    /// Islands can only be dragged while moving them was asked for.
    pub locked: bool,
    /// Pinned apps come first, and a line parts them from the others that are open.
    pub divider: bool,
    /// If rustyfiles is installed: its windows are shown under the icon of Explorer, which starts it.
    pub rustyfiles: bool,
    pub middle_click_closes: bool,
    pub labels: bool,
    pub disk: DiskShows,
    /// Islands that tell less than they could.
    pub sizes: BTreeMap<Island, Amount>,
    /// App ids. `None` until the first change: then the taskbar's own pins are used.
    pub pins: Option<Vec<String>>,
    pub hidden_apps: Vec<String>,
    pub icons: BTreeMap<String, String>,
    pub start_pins: Option<Vec<String>>,
    /// Persistent notification icon identities, in the order they were pinned.
    pub tray_pins: Vec<String>,
}

/// Which islands a screen has, and where.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Own {
    pub edge: Edge,
    pub align: Align,
    pub order: Vec<Island>,
    pub spots: BTreeMap<Island, Spot>,
}

impl Bar {
    /// The bar as a screen with its own set has it.
    pub fn on(&self, screen: &str) -> Option<Bar> {
        let o = self.own.get(screen)?.clone();
        Some(Bar { edge: o.edge, align: o.align, order: o.order, spots: o.spots, off: BTreeMap::new(), own: BTreeMap::new(), ..self.clone() })
    }
    /// Change the set a screen has: its own, or the one it shares.
    pub fn change(&mut self, screen: &str, f: impl FnOnce(&mut Bar)) {
        let Some(mut b) = self.on(screen) else { return f(self) };
        f(&mut b);
        let own = Own { edge: b.edge, align: b.align, order: std::mem::take(&mut b.order), spots: std::mem::take(&mut b.spots) };
        self.own.insert(screen.into(), own);
        let was = std::mem::take(self);
        *self = Bar { edge: was.edge, align: was.align, order: was.order, spots: was.spots, off: was.off, own: was.own, ..b };
    }
    /// Give a screen a set of its own, which begins as what it shows now, or let it share again.
    pub fn part(&mut self, screen: &str, own: bool) {
        if !own {
            self.own.remove(screen);
        } else if !self.own.contains_key(screen) {
            let order = self.order.iter().copied().filter(|i| self.shows(*i, screen)).collect();
            self.own.insert(screen.into(), Own { edge: self.edge, align: self.align, order, spots: self.spots.clone() });
        }
        self.off.remove(screen);
    }
    pub fn amount(&self, i: Island) -> Amount {
        self.sizes.get(&i).copied().unwrap_or_default()
    }
    /// Whether an island is on any screen.
    pub fn has(&self, i: Island) -> bool {
        self.order.contains(&i) || self.own.values().any(|o| o.order.contains(&i))
    }
    /// Show or hide an island in every set there is.
    pub fn show_in_all(&mut self, i: Island, on: bool) {
        self.show_everywhere(i, on);
        for o in self.own.values_mut() {
            if !on {
                o.order.retain(|x| *x != i);
            } else if !o.order.contains(&i) {
                o.order.push(i);
            }
        }
    }
    /// What every bar has, once.
    fn complete(order: &mut Vec<Island>) {
        let mut seen = std::collections::HashSet::new();
        order.retain(|i| seen.insert(*i));
        for (must, at) in [(Island::Pill, order.len() / 2), (Island::Status, 0), (Island::Apps, usize::MAX), (Island::Start, 0)] {
            if !order.contains(&must) {
                order.insert(at.min(order.len()), must);
            }
        }
    }
}

impl Bar {
    pub fn toggle_tray_pin(&mut self, key: &str) {
        if self.tray_pins.iter().any(|k| k == key) {
            self.tray_pins.retain(|k| k != key);
        } else {
            self.tray_pins.push(key.to_owned());
            for order in self.own.values_mut().map(|o| &mut o.order).chain([&mut self.order]) {
                if !order.contains(&Island::Tray) {
                    let at = order.iter().position(|i| *i == Island::Status).unwrap_or(0);
                    order.insert(at, Island::Tray);
                }
            }
        }
    }
}

impl Bar {
    /// Whether an island is on the bar of a screen.
    pub fn shows(&self, i: Island, screen: &str) -> bool {
        self.order.contains(&i) && (i.fixed() || !self.off.get(screen).is_some_and(|v| v.contains(&i)))
    }
    /// Show or hide an island on one of the `all` screens there are now, and leave it as it is on the others.
    pub fn show(&mut self, i: Island, screen: &str, on: bool, all: &[String]) {
        let shown: Vec<&String> = all.iter().filter(|s| if *s == screen { on } else { self.shows(i, s) }).collect();
        for s in all {
            let v = self.off.entry(s.clone()).or_default();
            v.retain(|x| *x != i);
            if !shown.contains(&s) {
                v.push(i);
            }
        }
        if shown.is_empty() {
            // Nowhere at all: then nothing needs to be measured for it either.
            self.show_everywhere(i, false);
        } else if !self.order.contains(&i) {
            self.order.push(i);
        }
        self.off.retain(|_, v| !v.is_empty());
    }
    pub fn show_everywhere(&mut self, i: Island, on: bool) {
        self.off.values_mut().for_each(|v| v.retain(|x| *x != i));
        self.off.retain(|_, v| !v.is_empty());
        if !on {
            self.order.retain(|x| *x != i);
        } else if !self.order.contains(&i) {
            self.order.push(i);
        }
    }
}

impl Bar {
    const MEASURED: [Island; 3] = [Island::Disk, Island::Memory, Island::Cpu];
    /// Whether islands have places of their own.
    pub fn split(&self) -> bool {
        !self.spots.is_empty()
    }
    pub fn edge_of(&self, i: Island) -> Edge {
        self.spots.get(&i).map_or(self.edge, |s| s.edge())
    }
    /// Where along its edge an island is, once some have places of their own.
    pub fn along(&self, i: Island) -> Align {
        match (self.spots.get(&i), self.align) {
            (Some(s), _) => s.along(),
            (None, _) if i == Island::Start && self.order.first() == Some(&i) => Align::Left,
            (None, _) if i == Island::ShowDesktop && self.order.last() == Some(&i) => Align::Right,
            (None, Align::Spread) => Align::Center,
            (None, a) => a,
        }
    }
    /// Whether anything is at that edge of a screen.
    pub fn uses(&self, edge: Edge, screen: &str) -> bool {
        if self.split() {
            self.order.iter().any(|i| self.edge_of(*i) == edge && self.shows(*i, screen))
        } else {
            self.edge == edge
        }
    }
    fn places(l: Layout) -> BTreeMap<Island, Spot> {
        let at = |i: &Island| match (l, i) {
            (_, Island::Start) => Spot::BottomLeft,
            (_, Island::Apps) => Spot::Bottom,
            (_, Island::ShowDesktop) => Spot::BottomRight,
            (Layout::Monitors, Island::Pill) => Spot::BottomRight,
            (Layout::Monitors, Island::Status | Island::Tray) => Spot::TopRight,
            (Layout::Monitors, _) | (_, Island::Pill) => Spot::Top,
            _ => Spot::BottomRight,
        };
        if l == Layout::Row {
            return BTreeMap::new();
        }
        Island::ALL.iter().map(|i| (*i, at(i))).collect()
    }
    /// The arrangement this is, unless it has been changed.
    pub fn layout(&self) -> Option<Layout> {
        let is = |l: &Layout| self.spots == Bar::places(*l) && (*l != Layout::Greeting || !Bar::MEASURED.iter().any(|i| self.order.contains(i)));
        [Layout::Row, Layout::Monitors, Layout::Greeting].into_iter().find(is)
    }
    pub fn arrange(&mut self, l: Layout) {
        let back = l == Layout::Monitors || self.layout() == Some(Layout::Greeting);
        // The clock goes into the corner, and later back to where it was.
        let was = self.layout() == Some(Layout::Greeting);
        if was != (l == Layout::Greeting) {
            self.order.retain(|o| *o != Island::Status);
            let next = if was { Island::Pill } else { Island::ShowDesktop };
            let at = self.order.iter().position(|o| *o == next).unwrap_or(self.order.len());
            self.order.insert(at, Island::Status);
        }
        self.spots = Bar::places(l);
        for i in Bar::MEASURED {
            if l == Layout::Greeting {
                self.show_everywhere(i, false);
            } else if back && !self.order.contains(&i) {
                // Between Start and the rest, where they are from the beginning.
                let at = self.order.iter().position(|o| !matches!(o, Island::Start | Island::Disk | Island::Memory)).unwrap_or(0);
                self.order.insert(at, i);
            }
        }
        if l != Layout::Row && self.dock == Dock::Island {
            self.dock = Dock::Shelf;
        }
    }
}

impl Bar {
    pub const ICON_SIZE_MIN: f32 = 16.0;
    pub const ICON_SIZE_MAX: f32 = 32.0;
    pub const GAP: f32 = 4.0;
    pub const GAP_MIN: f32 = -60.0;
    pub const GAP_MAX: f32 = 60.0;
    pub fn gap(&self, edge: Edge) -> f32 {
        self.gaps.get(&edge).copied().unwrap_or(Bar::GAP)
    }
    pub const MAGNIFICATION_MIN: f32 = 0.2;
    pub const MAGNIFICATION_MAX: f32 = 2.0;
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Home {
    pub media: bool,
    pub timer: bool,
    pub stash: bool,
    pub todo: bool,
    pub notifications: bool,
    pub calendar: bool,
    pub focus_minutes: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WeatherCfg {
    pub town: Option<Town>,
    pub units: Units,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SearchCfg {
    pub engine: Engine,
    pub files: bool,
    pub recent: bool,
    /// Every app below the pins in Start; without it the search still finds them.
    pub all_apps: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Alerts {
    pub do_not_disturb: bool,
    pub in_pill: bool,
    pub codes: bool,
    pub seconds: u32,
    pub agents: Agents,
    /// Screenshots wait in the pill for a moment, to be dragged somewhere.
    pub shots: bool,
    pub muted: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Games {
    pub step_aside: bool,
    pub exes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Feeds {
    pub github: String,
    pub calendars: Vec<String>,
    pub clipboard: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ai {
    /// Read what T3 Code knows.
    pub t3: bool,
    /// Read what the Claude app and Claude Code tell.
    pub claude: bool,
    pub codex: bool,
    /// Files and https addresses with numbers of one's own.
    pub sources: Vec<String>,
    pub number: Number,
    pub count: Count,
    pub detail: Detail,
    pub warn: bool,
    /// By account. For the others see `usage::seats`.
    pub accounts: BTreeMap<String, Seat>,
}

impl Default for General {
    fn default() -> Self {
        Self {
            language: crate::i18n::AUTO.into(),
            name: String::new(),
            size: Size::Normal,
            replace_taskbar: true,
            win_key: true,
            alt_tab: true,
            media_keys: true,
            clips_key: true,
            clock: Clock::Auto,
            week_starts_monday: true,
            welcomed: false,
            updates: true,
        }
    }
}
impl Default for Look {
    fn default() -> Self {
        Self {
            theme: Theme::Auto,
            glass: Glass::Live,
            tint: 0.62,
            accent: String::new(),
            font: String::new(),
            style: MotionStyle::Springy,
            speed: MotionSpeed::Normal,
            marquee: true,
            album_colour: true,
        }
    }
}
impl Default for Bar {
    fn default() -> Self {
        use Island::*;
        Self {
            edge: Edge::Bottom,
            align: Align::Center,
            start_button: StartButton::Orb,
            start_menu: StartMenu::Classic,
            start_sides: true,
            programs_aside: false,
            order: vec![Start, Disk, Memory, Cpu, Status, Pill, Apps, Ai],
            off: BTreeMap::new(),
            spots: BTreeMap::new(),
            own: BTreeMap::new(),
            all_screens: true,
            apps_on: AppsOn::Own,
            floating_panels: false,
            hide: Hide::Never,
            reserve_space: true,
            gaps: BTreeMap::new(),
            icon_size: 26.0,
            sizes: BTreeMap::new(),
            magnify: true,
            magnification: 1.0,
            dock: Dock::Island,
            divider: true,
            locked: false,
            rustyfiles: true,
            middle_click_closes: false,
            labels: true,
            disk: DiskShows::Free,
            pins: None,
            hidden_apps: vec![],
            icons: BTreeMap::new(),
            start_pins: None,
            tray_pins: vec![],
        }
    }
}
impl Default for Home {
    fn default() -> Self {
        Self { media: true, timer: true, stash: true, todo: true, notifications: true, calendar: true, focus_minutes: 25 }
    }
}
impl Default for WeatherCfg {
    fn default() -> Self {
        Self { town: None, units: Units::Celsius }
    }
}
impl Default for SearchCfg {
    fn default() -> Self {
        Self { engine: Engine::Google, files: true, recent: true, all_apps: true }
    }
}
impl Default for Alerts {
    fn default() -> Self {
        Self { do_not_disturb: false, in_pill: true, codes: true, seconds: 6, agents: Agents::Off, shots: true, muted: vec![] }
    }
}
impl Default for Games {
    fn default() -> Self {
        Self { step_aside: true, exes: vec![] }
    }
}
impl Default for Feeds {
    fn default() -> Self {
        Self { github: String::new(), calendars: vec![], clipboard: true }
    }
}

impl Default for Ai {
    fn default() -> Self {
        Self { t3: true, claude: true, codex: true, sources: vec![], number: Number::Fullest, count: Count::Left, detail: Detail::Rings, warn: true, accounts: BTreeMap::new() }
    }
}
impl Ai {
    /// What to show for a limit of which this share, 0–1, is used.
    pub fn shown(&self, used: f32) -> f32 {
        match self.count {
            Count::Left => 1.0 - used,
            Count::Used => used,
        }
    }
}
impl Config {
    /// The icon sizes the apps snap to.
    const ICONS: [f32; 3] = [20.0, 26.0, 32.0];
    /// How many sizes an island has. One means that it cannot be changed.
    pub fn steps(i: Island) -> usize {
        match i {
            Island::Apps | Island::Memory | Island::Cpu | Island::Disk | Island::Github | Island::Ai => 3,
            Island::Status | Island::Network | Island::ScreenTime => 2,
            _ => 1,
        }
    }
    /// The size of an island, from 0 for the smallest.
    pub fn step(&self, i: Island) -> usize {
        let near = |a: &usize, b: &usize| (Config::ICONS[*a] - self.bar.icon_size).abs().total_cmp(&(Config::ICONS[*b] - self.bar.icon_size).abs());
        let last = Config::steps(i) - 1;
        match i {
            Island::Apps => (0..3).min_by(near).unwrap_or(1),
            Island::Ai => match self.ai.detail {
                Detail::Rings => 0,
                Detail::Numbers => 1,
                Detail::Names => 2,
            },
            _ => match self.bar.amount(i) {
                Amount::Small => 0,
                Amount::Medium => 1.min(last),
                Amount::Full => last,
            },
        }
    }
    pub fn resize(&mut self, i: Island, step: usize) {
        let last = Config::steps(i) - 1;
        match (i, step.min(last)) {
            (_, _) if last == 0 => {}
            (Island::Apps, n) => self.bar.icon_size = Config::ICONS[n],
            (Island::Ai, n) => self.ai.detail = [Detail::Rings, Detail::Numbers, Detail::Names][n],
            (_, n) if n == last => {
                self.bar.sizes.remove(&i);
            }
            (_, n) => {
                self.bar.sizes.insert(i, if n == 0 { Amount::Small } else { Amount::Medium });
            }
        }
    }
    /// One bad value must not throw away the whole file, so each section is read on its own.
    pub fn parse(text: &str) -> Config {
        let Ok(t) = text.parse::<toml::Table>() else { return Config::default() };
        fn section<T: for<'a> Deserialize<'a> + Default + Serialize>(t: &toml::Table, k: &str) -> T {
            let Some(v) = t.get(k) else { return T::default() };
            if let Ok(x) = v.clone().try_into() {
                return x;
            }
            // Drop the keys that do not parse, keep the rest.
            let mut good = toml::Table::new();
            for (key, val) in v.as_table().into_iter().flatten() {
                let mut one = toml::Table::new();
                one.insert(key.clone(), val.clone());
                if toml::Value::Table(one).try_into::<T>().is_ok() {
                    good.insert(key.clone(), val.clone());
                }
            }
            toml::Value::Table(good).try_into().unwrap_or_default()
        }
        let mut c = Config {
            general: section(&t, "general"),
            look: section(&t, "look"),
            bar: section(&t, "bar"),
            home: section(&t, "home"),
            weather: section(&t, "weather"),
            search: section(&t, "search"),
            alerts: section(&t, "alerts"),
            games: section(&t, "games"),
            feeds: section(&t, "feeds"),
            ai: section(&t, "ai"),
        };
        c.repair();
        c
    }
    /// Does anything need the notifications of other programs? If not, nobody reads them.
    pub fn reads_notifications(&self) -> bool {
        self.home.notifications || self.alerts.in_pill || self.alerts.codes
    }
    pub fn repair(&mut self) {
        // A language this version does not have, from a newer one or a typo, follows the system.
        if crate::i18n::find(&self.general.language).is_none() {
            self.general.language = crate::i18n::AUTO.into();
        }
        self.bar.own.values_mut().map(|o| &mut o.order).chain([&mut self.bar.order]).for_each(Bar::complete);
        self.look.tint = if self.look.tint.is_finite() { self.look.tint.clamp(0.3, 0.95) } else { 0.62 };
        self.bar.magnification = if self.bar.magnification.is_finite() { self.bar.magnification.clamp(Bar::MAGNIFICATION_MIN, Bar::MAGNIFICATION_MAX) } else { 1.0 };
        self.bar.gaps.retain(|_, g| g.is_finite());
        self.bar.gaps.values_mut().for_each(|g| *g = g.clamp(Bar::GAP_MIN, Bar::GAP_MAX).round());
        self.bar.icon_size = if self.bar.icon_size.is_finite() { self.bar.icon_size.clamp(Bar::ICON_SIZE_MIN, Bar::ICON_SIZE_MAX).round() } else { 26.0 };
        if !matches!(self.look.accent.as_str(), "" | "windows") && Color::parse(&self.look.accent).is_none() {
            self.look.accent.clear();
        }
        self.alerts.seconds = self.alerts.seconds.clamp(2, 60);
        self.home.focus_minutes = self.home.focus_minutes.clamp(1, 240);
    }
    pub fn load(path: &Path) -> Config {
        let Some(t) = crate::store::read(path) else { return Config::default() };
        if t.parse::<toml::Table>().is_err() {
            // A slip made by hand would otherwise be lost for good with the next change.
            let _ = std::fs::copy(path, path.with_extension("broken.toml"));
        }
        Config::parse(&t)
    }
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let text = toml::to_string_pretty(self).map_err(std::io::Error::other)?;
        crate::store::write_atomic(path, text.as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn arrangements_can_be_told_apart_and_left_again() {
        let before = Bar::default();
        let mut b = before.clone();
        assert_eq!(b.layout(), Some(Layout::Row));
        for l in [Layout::Monitors, Layout::Greeting, Layout::Monitors, Layout::Greeting, Layout::Row] {
            b.arrange(l);
            assert_eq!(b.layout(), Some(l));
            assert_eq!(Config::parse(&toml::to_string_pretty(&Config { bar: b.clone(), ..Default::default() }).unwrap()).bar, b);
            assert_eq!(b.order.contains(&Island::Cpu), l != Layout::Greeting);
            assert_eq!((b.uses(Edge::Top, ""), b.uses(Edge::Bottom, "")), (l != Layout::Row, true));
        }
        assert_eq!(b.order, before.order, "everything is back in its place");
        b.spots.insert(Island::Pill, Spot::TopRight);
        assert_eq!((b.layout(), b.edge_of(Island::Pill), b.edge_of(Island::Apps), b.along(Island::Pill)), (None, Edge::Top, Edge::Bottom, Align::Right));
    }
    #[test]
    fn magnification_stays_in_its_range() {
        for (text, is) in [("", 1.0), ("magnification = 1.5", 1.5), ("magnification = 9.0", 2.0), ("magnification = -1.0", 0.2), ("magnification = nan", 1.0)] {
            assert_eq!(Config::parse(&format!("[bar]\n{text}")).bar.magnification, is, "{text}");
        }
    }
    #[test]
    fn islands_snap_to_their_sizes() {
        let mut c = Config::default();
        assert_eq!((c.step(Island::Apps), c.step(Island::Memory), c.step(Island::Status)), (1, 2, 1));
        for i in Island::ALL {
            for n in 0..Config::steps(*i) {
                c.resize(*i, n);
                assert_eq!(c.step(*i), n, "{i:?}");
                assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
            }
            c.resize(*i, 9);
            assert_eq!(c.step(*i), Config::steps(*i) - 1);
        }
        assert!(c.bar.sizes.is_empty(), "full is the usual");
    }
    #[test]
    fn a_screen_can_have_a_set_of_its_own() {
        let mut b = Bar::default();
        b.off.insert("b".into(), vec![Island::Cpu]);
        assert!(b.on("b").is_none());
        b.part("b", true);
        assert!(b.off.is_empty() && !b.on("b").unwrap().order.contains(&Island::Cpu), "it begins as what was there");
        let shared = b.order.clone();
        b.change("b", |b| b.arrange(Layout::Greeting));
        b.change("b", |b| b.show_everywhere(Island::Github, true));
        assert_eq!((b.on("b").unwrap().layout(), b.layout(), &b.order), (Some(Layout::Greeting), Some(Layout::Row), &shared));
        assert!(b.dock == Dock::Shelf, "the rest is the same for all");
        assert!(b.has(Island::Github) && b.on("b").unwrap().shows(Island::Github, "b"));
        b.change("a", |b| b.spots.clear());
        assert!(b.on("b").unwrap().split());
        assert_eq!(Config::parse(&toml::to_string_pretty(&Config { bar: b.clone(), ..Default::default() }).unwrap()).bar, b);
        b.show_in_all(Island::Github, false);
        assert!(!b.has(Island::Github));
        b.part("b", false);
        assert!(b.own.is_empty());
    }
    #[test]
    fn each_screen_has_its_own_islands() {
        let all = ["a".to_string(), "b".to_string()];
        let mut b = Bar::default();
        b.show(Island::Cpu, "b", false, &all);
        assert!(b.shows(Island::Cpu, "a") && !b.shows(Island::Cpu, "b") && b.shows(Island::Cpu, "a new one"));
        assert_eq!(Config::parse(&toml::to_string_pretty(&Config { bar: b.clone(), ..Default::default() }).unwrap()).bar, b);
        b.show(Island::Cpu, "a", false, &all);
        assert!(!b.order.contains(&Island::Cpu) && b.off.is_empty());
        b.show(Island::Cpu, "b", true, &all);
        assert!(!b.shows(Island::Cpu, "a") && b.shows(Island::Cpu, "b"));
        b.show_everywhere(Island::Cpu, true);
        assert!(all.iter().all(|s| b.shows(Island::Cpu, s)));
        b.off.insert("a".into(), vec![Island::Pill]);
        assert!(b.shows(Island::Pill, "a"), "every bar needs its pill");
    }
    #[test]
    fn middle_click_keeps_the_old_default_and_remembers_the_choice() {
        let mut c = Config::parse("[bar]\nmagnify = false");
        assert!(!c.bar.middle_click_closes);
        c.bar.middle_click_closes = true;
        let saved = Config::parse(&toml::to_string_pretty(&c).unwrap());
        assert!(saved.bar.middle_click_closes);
        assert!(!saved.bar.magnify);
    }

    #[test]
    fn round_trip() {
        let mut c = Config::default();
        c.bar.icons.insert("app".into(), "C:\\x.png".into());
        c.weather.town = Some(Town { name: "Łódź".into(), region: "PL".into(), lat: 51.7, lon: 19.4 });
        c.bar.pins = Some(vec!["a".into()]);
        assert!(!Config::parse("[bar]\nall_screens = false").bar.floating_panels);
        c.bar.floating_panels = true;
        assert!(!c.bar.order.contains(&Island::ShowDesktop));
        c.bar.order.push(Island::ShowDesktop);
        assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
    }

    #[test]
    fn tray_pins_keep_their_order_and_their_place_on_the_bar() {
        let mut c = Config::parse("[bar]\norder = [\"status\", \"pill\", \"apps\"]");
        assert!(c.bar.tray_pins.is_empty() && !c.bar.order.contains(&Island::Tray));
        c.bar.toggle_tray_pin("app:chat:1");
        c.bar.toggle_tray_pin("guid:2222");
        assert_eq!(c.bar.tray_pins, ["app:chat:1", "guid:2222"]);
        assert!(c.bar.order.windows(2).any(|pair| pair == [Island::Tray, Island::Status]));
        assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
        c.bar.toggle_tray_pin("app:chat:1");
        assert_eq!(c.bar.tray_pins, ["guid:2222"]);
        c.bar.order.rotate_left(2);
        c.bar.toggle_tray_pin("guid:2222");
        c.bar.toggle_tray_pin("app:chat:1");
        assert_eq!(c.bar.order.last(), Some(&Island::Tray));
        assert_eq!(c.bar.order.iter().filter(|i| **i == Island::Tray).count(), 1);
    }
    #[test]
    fn start_comes_first_until_it_is_moved() {
        // A file from before Start was an island of its own.
        let c = Config::parse("[bar]\norder = [\"status\", \"pill\", \"apps\"]");
        assert_eq!((c.bar.order[0], c.bar.align), (Island::Start, Align::Center));
        let c = Config::parse("[bar]\nalign = \"spread\"\norder = [\"status\", \"pill\", \"start\", \"apps\"]");
        assert_eq!((c.bar.order[2], c.bar.align), (Island::Start, Align::Spread));
        assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
    }
    #[test]
    fn languages_round_trip() {
        for lang in ["auto", "en", "pl", "ru"] {
            let c = Config::parse(&format!("[general]\nlanguage = \"{lang}\"\n"));
            assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
            assert_eq!(c.general.language, lang);
        }
        assert_eq!(Config::parse("[general]\nlanguage = \"unknown\"\n").general.language, "auto");
    }
    #[test]
    fn one_bad_value_costs_one_value() {
        let c = Config::parse("[look]\ntint = \"lots\"\nglass = \"solid\"\n[general]\nname = \"Ola\"\nsize = \"gigantic\"\n[bar]\norder = [\"cpu\", \"cpu\"]\n");
        assert_eq!((c.look.glass, c.look.tint, c.general.name.as_str(), c.general.size), (Glass::Solid, 0.62, "Ola", Size::Normal));
        for must in [Island::Start, Island::Pill, Island::Apps, Island::Status] {
            assert_eq!(c.bar.order.iter().filter(|i| **i == must).count(), 1);
        }
        assert_eq!(Config::parse("not toml ["), Config::default());
    }
    #[test]
    fn limits_count_down_unless_told_otherwise() {
        let ai = |s: &str| Config::parse(s).ai;
        assert_eq!((ai("").shown(0.25), ai("[ai]\ncount = \"used\"\n").shown(0.25)), (0.75, 0.25));
    }
    #[test]
    fn a_broken_file_is_kept() {
        let p = std::env::temp_dir().join(format!("smooth-{}.toml", std::process::id()));
        std::fs::write(&p, "[look\ntint = 0.5").unwrap();
        assert_eq!(Config::load(&p), Config::default());
        let copy = p.with_extension("broken.toml");
        assert_eq!(std::fs::read_to_string(&copy).unwrap(), "[look\ntint = 0.5");
        let _ = (std::fs::remove_file(p), std::fs::remove_file(copy));
    }
    #[test]
    fn values_are_clamped() {
        let c = Config::parse("[look]\ntint = 9.0\naccent = \"red\"\n[alerts]\nseconds = 0\n");
        assert_eq!((c.look.tint, c.look.accent.as_str(), c.alerts.seconds), (0.95, "", 2));
        assert_eq!(Config::parse("[look]\naccent = \"windows\"\n").look.accent, "windows");
    }
}
