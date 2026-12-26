//! Hiding the Windows taskbar, and always being able to bring it back.
//!
//! Before anything is hidden the original state is written to a file. As long as that file
//! exists the taskbar is ours to restore: on exit, by the guard process, or on the next start.
use crate::util::data_dir;
use smooth_core::config::Edge;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

fn note() -> PathBuf {
    data_dir().join("taskbar.txt")
}

/// Explorer's taskbars. The tray host of this app has the same class name and must not be touched.
pub fn explorer_bars() -> Vec<HWND> {
    let mut out = vec![];
    unsafe {
        for class in [w!("Shell_TrayWnd"), w!("Shell_SecondaryTrayWnd")] {
            let mut after = None;
            while let Ok(h) = FindWindowExW(None, after, class, None) {
                let mut pid = 0;
                GetWindowThreadProcessId(h, Some(&mut pid));
                if pid != GetCurrentProcessId() && crate::util::process_path(pid).is_some_and(|p| p.to_lowercase().ends_with("\\explorer.exe")) {
                    out.push(h);
                }
                after = Some(h);
            }
        }
    }
    out
}

// Commands of Explorer's taskbar. Microsoft does not document the numbers. The official ways look for the first taskbar and may find
// ours, or end in a message that no program can open this.
const RUN: usize = 401;
const SHOW_DESKTOP: usize = 407;

fn command(bar: HWND, id: usize) -> bool {
    unsafe { PostMessageW(Some(bar), WM_COMMAND, WPARAM(id), LPARAM(0)).is_ok() }
}
/// Hide all windows, or bring back those that were hidden. Explorer keeps track of them.
pub fn toggle_desktop() -> bool {
    explorer_bars().first().is_some_and(|b| command(*b, SHOW_DESKTOP))
}
/// Open the Start menu of Windows, also while its taskbar is hidden.
pub fn windows_start() -> bool {
    let Some(bar) = explorer_bars().first().copied() else { return false };
    let mut explorer = 0;
    unsafe {
        GetWindowThreadProcessId(bar, Some(&mut explorer));
        // It may take the keyboard, or typing would not search.
        let _ = AllowSetForegroundWindow(explorer);
        PostMessageW(Some(bar), WM_SYSCOMMAND, WPARAM(SC_TASKLIST as usize), LPARAM(0)).is_ok()
    }
}
/// Open the window that runs a command, and bring it to the front. Waits for it, so not for the interface.
pub fn run_dialog() -> bool {
    let Some(bar) = explorer_bars().first().copied() else { return false };
    let mut explorer = 0;
    unsafe { GetWindowThreadProcessId(bar, Some(&mut explorer)) };
    let dialogs = || {
        let (mut out, mut after) = (vec![], None);
        while let Ok(h) = unsafe { FindWindowExW(None, after, w!("#32770"), None) } {
            let mut pid = 0;
            unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
            if pid == explorer && unsafe { IsWindowVisible(h) }.as_bool() {
                out.push(h);
            }
            after = Some(h);
        }
        out
    };
    let before = dialogs();
    if !command(bar, RUN) {
        return false;
    }
    for _ in 0..50 {
        std::thread::sleep(Duration::from_millis(20));
        if let Some(h) = dialogs().into_iter().find(|h| !before.contains(h)) {
            crate::util::foreground(h);
            return true;
        }
    }
    false
}

fn data(h: HWND) -> APPBARDATA {
    APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, hWnd: h, ..Default::default() }
}
fn set_state(state: u32) {
    if let Some(h) = explorer_bars().first() {
        let mut d = data(*h);
        d.lParam = LPARAM(state as isize);
        unsafe { SHAppBarMessage(ABM_SETSTATE, &mut d) };
    }
}

/// Whoever asks Explorer for something waits for its answer, and on some computers that takes very long. So a thread
/// of its own does the asking, one thing after the other, and the interface never stands still for it.
fn ask(what: impl FnOnce() + Send + 'static) {
    type Job = Box<dyn FnOnce() + Send>;
    static ASKER: OnceLock<Sender<Job>> = OnceLock::new();
    let asker = ASKER.get_or_init(|| {
        let (tx, rx) = channel::<Job>();
        crate::util::thread("taskbar", move || rx.into_iter().for_each(|job| job()));
        tx
    });
    let _ = asker.send(Box::new(what));
}
/// Wait until all that was asked so far is done, but not for longer than that.
pub fn finish(time: Duration) -> bool {
    let (tx, rx) = channel();
    ask(move || {
        let _ = tx.send(());
    });
    let since = Instant::now();
    loop {
        match rx.recv_timeout(Duration::from_millis(5)) {
            Ok(()) => return true,
            Err(RecvTimeoutError::Timeout) if since.elapsed() < time => unsafe {
                // Explorer may be waiting for one of our windows itself. This lets them answer, and nothing else.
                let _ = PeekMessageW(&mut MSG::default(), None, 0, 0, PM_NOREMOVE | PM_QS_SENDMESSAGE);
            },
            Err(_) => return false,
        }
    }
}

/// It is being given back, so nobody may hide it again.
static RETURNED: AtomicBool = AtomicBool::new(false);

pub fn hidden() -> bool {
    note().exists()
}
pub fn hide() {
    ask(|| {
        let state = (!hidden()).then(|| unsafe { SHAppBarMessage(ABM_GETSTATE, &mut data(HWND::default())) } as u32);
        if state.is_some_and(|s| smooth_core::store::write_atomic(&note(), s.to_string().as_bytes()).is_err()) {
            return;
        }
        RETURNED.store(false, SeqCst);
        // Out of sight first: that needs no answer.
        cover();
        set_state(ABS_AUTOHIDE);
        cover();
    });
}
/// Hide what Explorer has shown again.
pub fn cover() {
    if RETURNED.load(SeqCst) || !hidden() {
        return;
    }
    for h in explorer_bars() {
        unsafe {
            if IsWindowVisible(h).as_bool() {
                // Not waiting: if Explorer hangs, the bar must not hang with it.
                let _ = ShowWindowAsync(h, SW_HIDE);
            }
        }
    }
}
/// After Explorer restarted: its new taskbar knows nothing of the old one.
pub fn cover_again() {
    cover();
    ask(|| {
        if !RETURNED.load(SeqCst) && hidden() {
            set_state(ABS_AUTOHIDE);
            cover();
        }
    });
}
/// Put everything back, without waiting for Explorer longer than that. The guard does what is not done by then.
pub fn give_back(time: Duration) {
    ask(restore);
    if !time.is_zero() {
        finish(time);
    }
}
/// Put everything back. Safe to call at any time, from any process, but it waits for Explorer.
pub fn restore() {
    let Ok(t) = std::fs::read_to_string(note()) else { return };
    let bars = explorer_bars();
    if bars.is_empty() {
        // Explorer is not running; it will start with a visible taskbar and the note stays for later.
        return;
    }
    RETURNED.store(true, SeqCst);
    let show = || {
        for h in &bars {
            unsafe {
                let _ = ShowWindowAsync(*h, SW_SHOWNA);
            }
        }
    };
    show();
    let state = t.trim().parse().unwrap_or(ABS_ALWAYSONTOP);
    set_state(state);
    tidy_ends(state & ABS_AUTOHIDE == 0);
    // Not before Explorer has answered. If it never does, there still is something for the guard to go by.
    let _ = std::fs::remove_file(note());
    // Another copy that is still running may have hidden it in the meantime.
    show();
}

/// A taskbar that hides itself can come back stuck in view, until the pointer passes over it.
/// Called once things have calmed down after `restore`.
pub fn settle() {
    let stuck = || unsafe {
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        explorer_bars().into_iter().any(|h| {
            let mut r = RECT::default();
            let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let ok = IsWindowVisible(h).as_bool() && GetWindowRect(h, &mut r).is_ok() && GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut m).as_bool();
            let s = m.rcMonitor;
            let inside = (r.right.min(s.right) - r.left.max(s.left)).max(0) * (r.bottom.min(s.bottom) - r.top.max(s.top)).max(0);
            // In use, or meant to be there: not stuck.
            ok && inside * 2 > (r.right - r.left) * (r.bottom - r.top) && !PtInRect(&r, p).as_bool()
        })
    };
    let state = unsafe { SHAppBarMessage(ABM_GETSTATE, &mut data(HWND::default())) } as u32;
    if state & ABS_AUTOHIDE != 0 && !hidden() && stuck() {
        set_state(ABS_ALWAYSONTOP);
        set_state(state);
    }
}

/// The screen-edge rectangle a strip reserves on `m`.
pub fn strip_rect(m: &crate::util::Monitor, edge: Edge, size: i32) -> RECT {
    let (s, all) = (size.max(0), RECT { left: m.x, top: m.y, right: m.x + m.w, bottom: m.y + m.h });
    match edge {
        Edge::Top => RECT { bottom: m.y + s, ..all },
        Edge::Bottom => RECT { top: all.bottom - s, ..all },
        Edge::Left => RECT { right: m.x + s, ..all },
        Edge::Right => RECT { left: all.right - s, ..all },
    }
}

/// Whether `work` (`left, top, right, bottom`) still overlaps the reserved edge strip.
pub fn strip_uncovered(work: (i32, i32, i32, i32), m: &crate::util::Monitor, edge: Edge, size: i32) -> bool {
    if size <= 0 {
        return false;
    }
    match edge {
        Edge::Top => work.1 < m.y + size,
        Edge::Bottom => work.3 > m.y + m.h - size,
        Edge::Left => work.0 < m.x + size,
        Edge::Right => work.2 > m.x + m.w - size,
    }
}

/// Current work area of `monitor` as `(left, top, right, bottom)`.
pub fn work_area(monitor: isize) -> Option<(i32, i32, i32, i32)> {
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe { GetMonitorInfoW(HMONITOR(monitor as _), &mut info).as_bool() }.then(|| {
        let r = info.rcWork;
        (r.left, r.top, r.right, r.bottom)
    })
}

// Explorer may take note of a strip and never keep it free, while its own taskbar is hidden. So what is left for maximized
// windows is also set without it. What was set is written down, for whoever has to tidy up after a crash.

/// Where `work` ends at an edge.
fn end(work: (i32, i32, i32, i32), edge: Edge) -> i32 {
    match edge {
        Edge::Left => work.0,
        Edge::Top => work.1,
        Edge::Right => work.2,
        Edge::Bottom => work.3,
    }
}
fn with_end(mut work: (i32, i32, i32, i32), edge: Edge, at: i32) -> (i32, i32, i32, i32) {
    *match edge {
        Edge::Left => &mut work.0,
        Edge::Top => &mut work.1,
        Edge::Right => &mut work.2,
        Edge::Bottom => &mut work.3,
    } = at;
    work
}
/// Where the work area has to end instead, if anywhere. Another program may keep more free than we do: only an end that
/// is `ours` moves outward again.
fn moved_end(work: (i32, i32, i32, i32), m: &crate::util::Monitor, edge: Edge, size: i32, ours: &[i32]) -> Option<i32> {
    let r = strip_rect(m, edge, size);
    let want = match edge {
        Edge::Left => r.right,
        Edge::Top => r.bottom,
        Edge::Right => r.left,
        Edge::Bottom => r.top,
    };
    let now = end(work, edge);
    (now != want && (strip_uncovered(work, m, edge, size) || ours.contains(&now))).then_some(want)
}
fn set_work_area(work: (i32, i32, i32, i32)) -> bool {
    let mut r = RECT { left: work.0, top: work.1, right: work.2, bottom: work.3 };
    r.right > r.left && r.bottom > r.top && unsafe { SystemParametersInfoW(SPI_SETWORKAREA, 0, Some(&mut r as *mut _ as *mut _), SPIF_SENDCHANGE) }.is_ok()
}

/// A line for each edge that was set: `x y w h edge end`, the edge as a place in `Edge::ALL`.
type Ends = Vec<([i32; 4], usize, i32)>;
fn ends_file() -> PathBuf {
    data_dir().join("space.txt")
}
fn read_ends(t: &str) -> Ends {
    let line = |l: &str| {
        let v: Vec<i32> = l.split(' ').map(|n| n.parse().ok()).collect::<Option<_>>()?;
        let &[x, y, w, h, edge, at] = v.as_slice() else { return None };
        (0..4).contains(&edge).then_some(([x, y, w, h], edge as usize, at))
    };
    t.lines().filter_map(line).collect()
}
fn write_ends(v: &Ends) -> String {
    v.iter().map(|([x, y, w, h], e, at)| format!("{x} {y} {w} {h} {e} {at}\n")).collect()
}
fn ends() -> Ends {
    std::fs::read_to_string(ends_file()).map(|t| read_ends(&t)).unwrap_or_default()
}
fn save_ends(v: &Ends) {
    if v.is_empty() {
        let _ = std::fs::remove_file(ends_file());
    } else {
        let _ = smooth_core::store::write_atomic(&ends_file(), write_ends(v).as_bytes());
    }
}

/// Let maximized windows end `size` before an edge; 0 gives the space back.
fn keep_free(m: &crate::util::Monitor, edge: Edge, size: i32) {
    let key = ([m.x, m.y, m.w, m.h], Edge::ALL.iter().position(|e| *e == edge).unwrap_or(0));
    let mut all = ends();
    let mut ours: Vec<i32> = all.iter().filter(|e| (e.0, e.1) == key).map(|e| e.2).collect();
    // The room of the hidden taskbar is ours as well.
    if size > 0 && hidden() {
        ours.extend(explorer_bars().into_iter().filter_map(|h| taskbar_end(h, m, edge)));
    }
    let Some(work) = work_area(m.id) else { return };
    if let Some(at) = moved_end(work, m, edge, size, &ours) {
        // Written down first: it must be possible to undo it.
        all.retain(|e| (e.0, e.1) != key);
        if size > 0 {
            all.push((key.0, key.1, at));
        }
        if size > 0 {
            save_ends(&all);
        }
        set_work_area(with_end(work, edge, at));
    }
    if size == 0 {
        all.retain(|e| (e.0, e.1) != key);
        save_ends(&all);
    }
}
/// Where a taskbar of Explorer begins, if it is at that edge of that screen.
fn taskbar_end(h: HWND, m: &crate::util::Monitor, edge: Edge) -> Option<i32> {
    let mut r = RECT::default();
    unsafe { GetWindowRect(h, &mut r) }.ok()?;
    let there = r.right > r.left && r.bottom > r.top && r.left >= m.x && r.top >= m.y && r.left < m.x + m.w && r.top < m.y + m.h;
    let flat = r.right - r.left > r.bottom - r.top;
    let (mx, my) = ((r.left + r.right) / 2 > m.x + m.w / 2, (r.top + r.bottom) / 2 > m.y + m.h / 2);
    let (at, begins) = match (flat, mx, my) {
        (true, _, true) => (Edge::Bottom, r.top),
        (true, _, false) => (Edge::Top, r.bottom),
        (false, true, _) => (Edge::Right, r.left),
        (false, false, _) => (Edge::Left, r.right),
    };
    (there && at == edge).then_some(begins)
}
/// Undo what is written down, and make room for the taskbars that are back.
fn tidy_ends(taskbars: bool) {
    let screens = crate::util::monitors();
    for (rect, edge, _) in ends() {
        if let Some(m) = screens.iter().find(|m| [m.x, m.y, m.w, m.h] == rect) {
            keep_free(m, Edge::ALL[edge], 0);
        }
    }
    save_ends(&vec![]);
    if !taskbars {
        return;
    }
    for (m, h) in screens.iter().flat_map(|m| explorer_bars().into_iter().map(move |h| (m, h))) {
        for &edge in Edge::ALL {
            let (Some(at), Some(work)) = (taskbar_end(h, m, edge), work_area(m.id)) else { continue };
            let size = match edge {
                Edge::Left => at - m.x,
                Edge::Top => at - m.y,
                Edge::Right => m.x + m.w - at,
                Edge::Bottom => m.y + m.h - at,
            };
            if let Some(at) = moved_end(work, m, edge, size, &[]) {
                set_work_area(with_end(work, edge, at));
            }
        }
    }
}

/// Reserves a strip along the screen edge, so maximised windows do not go under the bar.
pub struct Strip {
    hwnd: isize,
    /// The screen and the edge it was last set for.
    place: std::cell::RefCell<Option<(crate::util::Monitor, Edge)>>,
}
impl Strip {
    pub fn new(hwnd: isize, message: u32) -> Strip {
        ask(move || {
            let mut d = data(crate::util::hwnd(hwnd));
            d.uCallbackMessage = message;
            unsafe { SHAppBarMessage(ABM_NEW, &mut d) };
        });
        Strip { hwnd, place: Default::default() }
    }
    pub fn set(&self, m: &crate::util::Monitor, edge: Edge, size: i32) {
        let rc = strip_rect(m, edge, size);
        self.place.replace(Some((m.clone(), edge)));
        let (m, side) = (m.clone(), edge);
        let edge = match edge {
            Edge::Top => ABE_TOP,
            Edge::Bottom => ABE_BOTTOM,
            Edge::Left => ABE_LEFT,
            Edge::Right => ABE_RIGHT,
        };
        let hwnd = self.hwnd;
        ask(move || {
            let mut d = data(crate::util::hwnd(hwnd));
            d.uEdge = edge;
            d.rc = rc;
            // No ABM_QUERYPOS: the bar's place is fixed, only the reservation matters.
            unsafe { SHAppBarMessage(ABM_SETPOS, &mut d) };
            keep_free(&m, side, size);
        });
    }
}
impl Drop for Strip {
    fn drop(&mut self) {
        let (h, place) = (self.hwnd, self.place.take());
        ask(move || {
            unsafe { SHAppBarMessage(ABM_REMOVE, &mut data(crate::util::hwnd(h))) };
            if let Some((m, edge)) = place {
                keep_free(&m, edge, 0);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "shows the real desktop twice, run with Smooth replacing the taskbar"]
    fn show_desktop_minimizes_and_restores_a_window() {
        unsafe {
            let h = CreateWindowExW(WS_EX_APPWINDOW, w!("STATIC"), w!("Smooth test"), WS_OVERLAPPEDWINDOW | WS_VISIBLE, 80, 80, 240, 100, None, None, None, None).unwrap();
            let settle = || {
                let until = Instant::now() + Duration::from_millis(800);
                while Instant::now() < until {
                    let mut msg = MSG::default();
                    while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                        DispatchMessageW(&msg);
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
            };
            settle();
            for minimized in [true, false] {
                assert!(toggle_desktop());
                settle();
                assert_eq!(IsIconic(h).as_bool(), minimized);
            }
            DestroyWindow(h).unwrap();
        }
    }

    #[test]
    fn strip_rect_and_work_area_check_top_and_bottom() {
        let m = crate::util::Monitor { id: 1, name: String::new(), x: -1920, y: 120, w: 1920, h: 1200, scale: 1.0, primary: false };
        let bottom = strip_rect(&m, Edge::Bottom, 60);
        assert_eq!((bottom.left, bottom.top, bottom.right, bottom.bottom), (-1920, 1260, 0, 1320));
        let top = strip_rect(&m, Edge::Top, 60);
        assert_eq!((top.left, top.top, top.right, top.bottom), (-1920, 120, 0, 180));

        let (left, right) = (strip_rect(&m, Edge::Left, 60), strip_rect(&m, Edge::Right, 60));
        assert_eq!((left.left, left.right, right.left, right.right), (-1920, -1860, -60, 0));
        assert!(strip_uncovered((-1920, 120, -60, 1320), &m, Edge::Left, 60) && !strip_uncovered((-1920, 120, -60, 1320), &m, Edge::Right, 60));
        // Full monitor work area leaves the strip uncovered.
        assert!(strip_uncovered((-1920, 120, 0, 1320), &m, Edge::Bottom, 60));
        assert!(strip_uncovered((-1920, 120, 0, 1320), &m, Edge::Top, 60));
        // Exact reservation or extra space reserved by another bar is covered.
        assert!(!strip_uncovered((-1920, 120, 0, 1260), &m, Edge::Bottom, 60));
        assert!(!strip_uncovered((-1920, 120, 0, 1200), &m, Edge::Bottom, 60));
        assert!(!strip_uncovered((-1920, 180, 0, 1320), &m, Edge::Top, 60));
        assert!(!strip_uncovered((-1920, 220, 0, 1320), &m, Edge::Top, 60));
        assert!(!strip_uncovered((-1920, 120, 0, 1320), &m, Edge::Bottom, 0));
    }
    #[test]
    fn only_our_own_space_is_given_back() {
        let m = crate::util::Monitor { id: 1, name: String::new(), x: 0, y: 0, w: 2560, h: 1440, scale: 1.25, primary: true };
        let work = (0, 0, 2560, 1380);
        // More is needed than is free, at any edge.
        assert_eq!(moved_end(work, &m, Edge::Bottom, 73, &[]), Some(1367));
        assert_eq!(moved_end(work, &m, Edge::Left, 60, &[]), Some(60));
        assert_eq!(moved_end(work, &m, Edge::Right, 60, &[]), Some(2500));
        assert_eq!(moved_end(work, &m, Edge::Top, 73, &[]), Some(73));
        // Less is needed: only where we or the hidden taskbar had taken it.
        assert_eq!(moved_end(work, &m, Edge::Bottom, 40, &[]), None);
        assert_eq!(moved_end(work, &m, Edge::Bottom, 40, &[1380]), Some(1400));
        assert_eq!(moved_end(work, &m, Edge::Bottom, 0, &[1380]), Some(1440));
        assert_eq!(moved_end(work, &m, Edge::Bottom, 60, &[1380]), None);
        assert_eq!(with_end(work, Edge::Left, 60), (60, 0, 2560, 1380));

        let v = vec![([-1920, 0, 1920, 1080], 1, 73), ([0, 0, 2560, 1440], 0, 1367)];
        assert_eq!(read_ends(&write_ends(&v)), v);
        assert!(read_ends("1 2 3\n0 0 1 1 9 5\nnonsense").is_empty());
    }
    #[test]
    #[ignore = "resizes the maximized windows of the real desktop for a moment"]
    fn space_is_kept_free_at_the_sides_and_given_back() {
        let m = crate::util::monitors().into_iter().find(|m| m.primary).unwrap();
        let before = work_area(m.id).unwrap();
        for (edge, size) in [(Edge::Left, 70), (Edge::Right, 70), (Edge::Top, 80)] {
            let h = unsafe { CreateWindowExW(WS_EX_TOOLWINDOW, w!("STATIC"), w!(""), WS_POPUP, 0, 0, 0, 0, None, None, None, None) }.unwrap();
            let s = Strip::new(h.0 as isize, WM_APP + 2);
            for size in [size, size / 2] {
                s.set(&m, edge, size);
                assert!(finish(Duration::from_secs(3)));
                let r = strip_rect(&m, edge, size);
                let want = [r.right, r.bottom, r.left][[Edge::Left, Edge::Top, Edge::Right].iter().position(|e| *e == edge).unwrap()];
                assert_eq!(work_area(m.id), Some(with_end(before, edge, want)), "{edge:?}");
            }
            drop(s);
            assert!(finish(Duration::from_secs(3)));
            assert_eq!(work_area(m.id), Some(before), "{edge:?} given back");
            unsafe { DestroyWindow(h) }.unwrap();
        }
    }
    #[test]
    #[ignore = "opens a window of Windows for a moment"]
    fn the_run_window_comes_to_the_front() {
        assert!(run_dialog());
        std::thread::sleep(Duration::from_millis(200));
        unsafe {
            let h = GetForegroundWindow();
            let mut name = [0; 20];
            let n = GetClassNameW(h, &mut name) as usize;
            assert_eq!(String::from_utf16_lossy(&name[..n]), "#32770");
            PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)).unwrap();
        }
    }
    #[test]
    fn nobody_waits_for_an_explorer_that_does_not_answer() {
        let (tx, rx) = channel::<()>();
        let (done, order) = channel();
        let first = done.clone();
        ask(move || {
            let _ = rx.recv();
            let _ = first.send(1);
        });
        ask(move || {
            let _ = done.send(2);
        });
        assert!(!finish(Duration::from_millis(30)), "it is still busy, and we go on");
        drop(tx);
        assert!(finish(Duration::from_secs(5)));
        assert_eq!(order.iter().collect::<Vec<_>>(), [1, 2]);
    }
}
