//! Gives WidBar a place to live while Smooth replaces the Windows taskbar.
//! WidBar puts widgets into windows of class Shell_SecondaryTrayWnd (taskbars of other monitors), so this shows an
//! empty, see-through one. Our build of Smooth (smooth.patch) leaves a gap for it left of the clock and says where;
//! with any other Smooth it goes to the right end of the bar. WidBar's config.json must have MonitorIndex 1 for the widget.
//! It also puts an invisible show-desktop button into the bottom right corner, like the Windows taskbar has.
//! Holding something dragged over it shows the desktop too, to drop it there.
//! And it moves EarTrumpet's panel and menu from the corner of the screen to above the icon clicked in Smooth.
//! Build: rustc -O -C target-feature=+crt-static widbar-smooth.rs
//! shortcut: one primary monitor with Smooth's bar at the bottom, extend if either changes.
#![windows_subsystem = "windows"]
#![allow(non_snake_case)]
use std::cell::Cell;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicIsize, Ordering::Relaxed};
use std::time::Instant;
type H = *mut core::ffi::c_void;
#[repr(C)] #[derive(Default, Clone, Copy, PartialEq)] struct Rect { l: i32, t: i32, r: i32, b: i32 }
#[repr(C)] struct Class { style: u32, wproc: unsafe extern "system" fn(H, u32, usize, isize) -> isize, a: i32, b: i32, inst: H, icon: H, cursor: H, brush: H, menu: *const u16, name: *const u16 }
#[repr(C)] struct Msg { h: H, m: u32, w: usize, l: isize, t: u32, x: i32, y: i32, p: u32 }
#[link(name = "user32")] extern "system" {
    fn RegisterClassW(c: *const Class) -> u16;
    fn CreateWindowExW(ex: u32, c: *const u16, t: *const u16, s: u32, x: i32, y: i32, w: i32, h: i32, p: H, m: H, i: H, l: H) -> H;
    fn DefWindowProcW(h: H, m: u32, w: usize, l: isize) -> isize;
    fn GetMessageW(m: *mut Msg, h: H, a: u32, b: u32) -> i32;
    fn DispatchMessageW(m: *const Msg) -> isize;
    fn SetTimer(h: H, id: usize, ms: u32, f: H) -> usize;
    fn FindWindowW(c: *const u16, t: *const u16) -> H;
    fn FindWindowExW(p: H, a: H, c: *const u16, t: *const u16) -> H;
    fn SetWindowRgn(h: H, r: H, d: i32) -> i32;
    fn SetLayeredWindowAttributes(h: H, key: u32, alpha: u8, f: u32) -> i32;
    fn PostMessageW(h: H, m: u32, w: usize, l: isize) -> i32;
    fn SetPropW(h: H, n: *const u16, v: isize) -> i32;
    fn GetPropW(h: H, n: *const u16) -> isize;
    fn GetForegroundWindow() -> H;
    fn GetClassNameW(h: H, b: *mut u16, n: i32) -> i32;
    fn GetWindowRect(h: H, r: *mut Rect) -> i32;
    fn GetSystemMetrics(i: i32) -> i32;
    fn GetDpiForWindow(h: H) -> u32;
    fn SystemParametersInfoW(a: u32, b: u32, r: *mut Rect, f: u32) -> i32;
    fn IsWindowVisible(h: H) -> i32;
    fn ShowWindow(h: H, c: i32) -> i32;
    fn SetWindowPos(h: H, after: H, x: i32, y: i32, w: i32, he: i32, f: u32) -> i32;
    fn GetWindowThreadProcessId(h: H, p: *mut u32) -> u32;
    fn SetWinEventHook(a: u32, b: u32, m: H, f: unsafe extern "system" fn(H, u32, H, i32, i32, u32, u32), pid: u32, tid: u32, flags: u32) -> H;
    fn GetAncestor(h: H, f: u32) -> H;
    fn GetWindowLongW(h: H, i: i32) -> i32;
    fn UnhookWinEvent(h: H) -> i32;
    fn SetProcessDpiAwarenessContext(c: isize) -> i32;
}
#[link(name = "ole32")] extern "system" { fn OleInitialize(r: H) -> i32; fn RegisterDragDrop(h: H, t: H) -> i32; }
#[link(name = "dwmapi")] extern "system" { fn DwmFlush() -> i32; }
#[link(name = "gdi32")] extern "system" { fn CreateRectRgn(l: i32, t: i32, r: i32, b: i32) -> H; }
#[link(name = "kernel32")] extern "system" {
    fn GetModuleHandleW(n: *const u16) -> H;
    fn CreateMutexW(a: H, own: i32, n: *const u16) -> H;
    fn GetLastError() -> u32;
}
const CORNER: &str = "SmoothShowDesktop";
fn w(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }

unsafe fn fullscreen(screen: Rect) -> bool {
    let f = GetForegroundWindow();
    let mut name = [0u16; 64];
    let n = GetClassNameW(f, name.as_mut_ptr(), 64).max(0) as usize;
    let name = String::from_utf16_lossy(&name[..n]);
    let mut r = Rect::default();
    // A maximised window ends above the bar, so only a real fullscreen one reaches every edge.
    !["Progman", "WorkerW"].contains(&name.as_str()) && !name.starts_with("Smooth") && GetWindowRect(f, &mut r) != 0
        && r.l <= screen.l && r.t <= screen.t && r.r >= screen.r && r.b >= screen.b
}
/// Explorer's own taskbar does the toggling. Smooth has a window of the same class, but without the parts inside.
unsafe fn toggle_desktop() {
    let (class, part) = (w("Shell_TrayWnd"), w("TrayNotifyWnd"));
    let mut h = null_mut();
    loop {
        h = FindWindowExW(null_mut(), h, class.as_ptr(), null());
        if h.is_null() { return; }
        if !FindWindowExW(h, null_mut(), part.as_ptr(), null()).is_null() { PostMessageW(h, 0x111, 407, 0); return; }
    }
}
thread_local! { static AT: Cell<Option<(f32, i32)>> = const { Cell::new(None) }; }
unsafe fn owner(h: H) -> u32 { let mut pid = 0; GetWindowThreadProcessId(h, &mut pid); pid }
thread_local! { static PICTURE: Cell<(H, H)> = const { Cell::new((null_mut(), null_mut())) }; }
/// WidBar puts the picture back to where it had it a moment after each move. Undo that before anyone sees it.
unsafe extern "system" fn moved(_: H, _: u32, h: H, _: i32, _: i32, _: u32, _: u32) {
    let mut r = Rect::default();
    if let Some((x, wide)) = AT.get() {
        if GetWindowRect(h, &mut r) == 0 { return; }
        let x = x.round() as i32;
        if h == PICTURE.get().0 {
            if r.l != x { SetWindowPos(h, null_mut(), x, 0, 0, 0, 0x15); }
        } else if owner(h) != 0 && owner(h) == owner(PICTURE.get().0) && GetAncestor(h, 2) == h && IsWindowVisible(h) != 0 && r.r - r.l > wide {
            // Its panel opens above where WidBar believes the widget to be.
            let left = (x + (wide - (r.r - r.l)) / 2).clamp(0, GetSystemMetrics(0) - (r.r - r.l));
            if r.l != left { SetWindowPos(h, null_mut(), left, r.t, 0, 0, 0x15); }
        }
    }
}
thread_local! { static EAR: Cell<(H, H)> = const { Cell::new((null_mut(), null_mut())) }; }
/// Moves EarTrumpet's panel and menu above the icon. Its settings and mixer are ordinary windows, not topmost.
unsafe extern "system" fn popped(_: H, _: u32, h: H, object: i32, _: i32, _: u32, _: u32) {
    let click = GetPropW(FindWindowW(w(CORNER).as_ptr(), null()), w("click").as_ptr()) as i32;
    let (mut r, mut work, wide) = (Rect::default(), Rect::default(), GetSystemMetrics(0));
    if click == 0 || object != 0 || h.is_null() || owner(h) != owner(EAR.get().0) || GetAncestor(h, 2) != h { return; }
    if IsWindowVisible(h) == 0 || GetWindowLongW(h, -20) & 8 == 0 || GetWindowRect(h, &mut r) == 0 { return; }
    SystemParametersInfoW(48, 0, &mut work, 0);
    let px = |dip: i32| dip * GetDpiForWindow(h) as i32 / 96;
    let mut top = r.t;
    if h != EAR.get().0 {
        // The menu covers the bar or sits in the corner. Its submenus open beside it, tooltips are small: leave those.
        if r.r - r.l < 50 || r.b <= work.b && r.r < wide - px(20) { return; }
        top = r.t.min(work.b - px(8) - (r.b - r.t));
    }
    let left = (click - 0x10000 - (r.r - r.l) / 2).clamp(0, wide - (r.r - r.l));
    if (left, top) != (r.l, r.t) { SetWindowPos(h, null_mut(), left, top, 0, 0, 0x15); }
}
/// Finds EarTrumpet, again after it was restarted.
unsafe fn listen() {
    let (ear, hook) = EAR.get();
    if owner(ear) != 0 && !hook.is_null() { return; }
    UnhookWinEvent(hook);
    let (title, mut h) = (w("EarTrumpet"), null_mut());
    loop {
        h = FindWindowExW(null_mut(), h, null(), title.as_ptr());
        let mut name = [0u16; 32];
        let n = GetClassNameW(h, name.as_mut_ptr(), 32).max(0) as usize;
        if h.is_null() || String::from_utf16_lossy(&name[..n]).starts_with("HwndWrapper[EarTrumpet") { break; }
    }
    let pid = owner(h);
    EAR.set((h, if pid == 0 { null_mut() } else { SetWinEventHook(0x8002, 0x800B, null_mut(), popped, pid, 0, 0) }));
}
/// Brings the widget to its place, on the springs the bar itself moves on (crates/motion of Smooth).
unsafe fn slide(h: H, corner: H, widget: H, wide: i32, high: i32, home: i32) {
    // The picture is a window of its own, beside the one that takes the clicks.
    let picture = FindWindowExW(h, null_mut(), w("WinUIDesktopWin32WindowClass").as_ptr(), null());
    // Process 0 would mean every program, so try again later then.
    if PICTURE.get().0 != picture || PICTURE.get().1.is_null() {
        UnhookWinEvent(PICTURE.get().1);
        let pid = owner(picture);
        PICTURE.set((picture, if pid == 0 { null_mut() } else { SetWinEventHook(0x8002, 0x800B, null_mut(), moved, pid, 0, 0) })); // from SHOW to LOCATIONCHANGE
    }
    let put = |x: i32| for part in [widget, picture] {
        let mut r = Rect::default();
        if GetWindowRect(part, &mut r) != 0 && r.l != x { SetWindowPos(part, null_mut(), x, 0, 0, 0, 0x15); } // NOSIZE | NOZORDER | NOACTIVATE
    };
    // Only the widget itself may catch clicks.
    let clip = |l: i32, r: i32| { SetWindowRgn(h, CreateRectRgn(l, 0, r, high), 1); };
    let goal = || match GetPropW(corner, w("place").as_ptr()) as i32 { 0 | 1 => home, p => p - 0x10000 };
    let (mut x, mut v) = (goal() as f32, 0f32);
    let (was, mut opened) = (AT.take(), false);
    if let Some((from, _)) = was.filter(|_| IsWindowVisible(h) != 0) {
        x = from;
        let (began, mut last) = (Instant::now(), Instant::now());
        // The bar is told at the same time, but what it does is seen this much later (measured). Without waiting we run ahead.
        const BEHIND: u128 = 20;
        let (mut target, mut news) = (x, None);
        while (x - goal() as f32).abs() > 0.5 || v.abs() > 20.0 {
            if began.elapsed().as_secs() >= 2 { break; }
            if !opened { clip(0, home + wide); opened = true; }
            DwmFlush();
            let open = GetPropW(corner, w("place").as_ptr()) >> 32 != 0;
            let (omega, zeta) = if open { (15.0, 0.78) } else { (19.0, 1.0) };
            let mut left = last.elapsed().as_secs_f32().min(0.05);
            last = Instant::now();
            if goal() as f32 == target {
                news = None;
            } else if news.get_or_insert(last).elapsed().as_millis() >= BEHIND {
                (target, news) = (goal() as f32, None);
            }
            while left > 0.0 {
                let dt = left.min(0.001);
                v += (omega * omega * (target - x) - 2.0 * zeta * omega * v) * dt;
                x += v * dt;
                left -= dt;
            }
            put(x.round() as i32);
        }
        x = goal() as f32;
    }
    put(x.round() as i32);
    if opened || was != Some((x, wide)) { clip(x as i32, x as i32 + wide); }
    AT.set(Some((x, wide)));
}
/// Lets every click through to the bar below, which this window covers from end to end.
unsafe fn no_clicks(h: H) { SetWindowRgn(h, CreateRectRgn(0, 0, 0, 0), 1); }
unsafe fn tick(h: H) {
    listen();
    let screen = Rect { l: 0, t: 0, r: GetSystemMetrics(0), b: GetSystemMetrics(1) };
    let mut work = Rect::default();
    SystemParametersInfoW(48, 0, &mut work, 0); // SPI_GETWORKAREA
    let strip = screen.b - work.b;
    let smooth = !FindWindowW(w("SmoothShellHost").as_ptr(), null()).is_null();
    let corner = FindWindowW(w(CORNER).as_ptr(), null());
    let place = GetPropW(corner, w("place").as_ptr());
    let show = smooth && strip > 0 && !fullscreen(screen);
    if show {
        let px = |dip: i32| dip * GetDpiForWindow(h) as i32 / 96;
        let high = px(48).min(strip);
        let top = work.b + (strip - high) / 2;
        let mut now = Rect::default();
        GetWindowRect(h, &mut now);
        let widget = FindWindowExW(h, null_mut(), w("WidBarRemotePreviewOverlay").as_ptr(), null());
        let mut inner = Rect::default();
        let inside = !widget.is_null() && GetWindowRect(widget, &mut inner) != 0 && inner.l >= now.l && inner.r <= now.r;
        // WidBar hides a widget it finds no room for, or first puts it far outside, and only looks again when this
        // window changes. So nudge it for a while, and keep the room meanwhile, else it would never find any.
        static LOST: AtomicIsize = AtomicIsize::new(0);
        let lost = if widget.is_null() || inside && IsWindowVisible(widget) != 0 { 0 } else { (LOST.load(Relaxed) + 1).min(100) };
        LOST.store(lost, Relaxed);
        // As wide as the screen and never moving, else WidBar would place the widget anew each time.
        let whole = Rect { l: 0, t: top, r: screen.r - px(8) - (lost / 20 % 2) as i32, b: top + high };
        if now != whole {
            SetWindowPos(h, null_mut(), whole.l, whole.t, whole.r, high, 0x14); // NOZORDER | NOACTIVATE
            SetWindowPos(FindWindowExW(h, null_mut(), w("TrayNotifyWnd").as_ptr(), null()), null_mut(), whole.r - 2, 0, 2, high, 0x14);
        }
        let there = inside && lost < 100;
        let wide = inner.r - inner.l;
        let width = if there { wide as isize } else { 0 };
        if GetPropW(corner, w("width").as_ptr()) != width || place == 0 {
            SetPropW(corner, w("width").as_ptr(), width);
            PostMessageW(FindWindowW(w("SmoothShellHost").as_ptr(), null()), 0, 0, 0); // WM_NULL: have a look
        }
        if there {
            slide(h, corner, widget, wide, high, whole.r - px(8) - wide);
        } else if AT.take().is_some() {
            no_clicks(h); // the widget is gone, and so is the reason to catch any
        }
    }
    SetTimer(h, 1, 100, null_mut());
    if show {
        let wide = 8 * GetDpiForWindow(h) as i32 / 96;
        let mut now = Rect::default();
        GetWindowRect(corner, &mut now);
        if now != (Rect { l: screen.r - wide, t: work.b, r: screen.r, b: screen.b }) { SetWindowPos(corner, -1isize as H, screen.r - wide, work.b, wide, strip, 0x10); }
    }
    // "Show desktop" lifts the desktop above even topmost windows, so come back up whenever another window is in front.
    static LAST: AtomicIsize = AtomicIsize::new(0);
    let front = GetForegroundWindow() as isize;
    let raise = LAST.swap(front, Relaxed) != front;
    let host = h;
    for h in [h, corner] {
        let show = show && (h != host || place as i32 != 1); // Smooth has no place for the widget right now
        if raise { SetWindowPos(h, -1isize as H, 0, 0, 0, 0, 0x13); } // NOSIZE | NOMOVE | NOACTIVATE
        if show != (IsWindowVisible(h) != 0) { ShowWindow(h, if show { 8 } else { 0 }); } // SW_SHOWNA / SW_HIDE
    }
}
unsafe extern "system" fn wproc(h: H, m: u32, a: usize, l: isize) -> isize {
    match m {
        0x113 => { tick(h); 0 }        // WM_TIMER
        0x21 => 3,                     // WM_MOUSEACTIVATE: never take the focus
        0x14 => 1,                     // WM_ERASEBKGND
        _ => DefWindowProcW(h, m, a, l),
    }
}
unsafe extern "system" fn corner_proc(h: H, m: u32, a: usize, l: isize) -> isize {
    match m {
        0x8000 => { tick(FindWindowW(w("Shell_SecondaryTrayWnd").as_ptr(), null())); 0 } // WM_APP: Smooth moved the place
        0x202 => { toggle_desktop(); 0 } // WM_LBUTTONUP
        0x21 => 3,
        _ => DefWindowProcW(h, m, a, l),
    }
}
thread_local! { static HELD: Cell<Option<Instant>> = const { Cell::new(None) }; } // since when something is held over the corner
/// The functions of IDropTarget, in its order. A point of two i32 is passed as one i64.
#[repr(C)] struct Drop {
    query: unsafe extern "system" fn(H, *const u128, *mut H) -> i32,
    add: unsafe extern "system" fn(H) -> u32,
    release: unsafe extern "system" fn(H) -> u32,
    enter: unsafe extern "system" fn(H, H, u32, i64, *mut u32) -> i32,
    over: unsafe extern "system" fn(H, u32, i64, *mut u32) -> i32,
    leave: unsafe extern "system" fn(H) -> i32,
    drop: unsafe extern "system" fn(H, H, u32, i64, *mut u32) -> i32,
}
unsafe extern "system" fn query(this: H, id: *const u128, out: *mut H) -> i32 {
    const UNKNOWN: u128 = 0x46000000_000000C0_00000000_00000000;
    let id = id.read_unaligned();
    let ok = id == UNKNOWN || id == UNKNOWN | 0x122; // IDropTarget
    *out = if ok { this } else { null_mut() };
    if ok { 0 } else { 0x8000_4002u32 as i32 } // E_NOINTERFACE
}
unsafe extern "system" fn count(_: H) -> u32 { 1 } // it lives as long as the program
unsafe extern "system" fn enter(_: H, _: H, _: u32, _: i64, effect: *mut u32) -> i32 { HELD.set(Some(Instant::now())); *effect = 0; 0 }
unsafe extern "system" fn over(_: H, _: u32, _: i64, effect: *mut u32) -> i32 {
    *effect = 0; // nothing can be dropped on the corner itself
    // Once per visit; coming back to the corner brings the windows back.
    if HELD.get().is_some_and(|t| t.elapsed().as_millis() >= 400) { HELD.set(None); toggle_desktop(); }
    0
}
unsafe extern "system" fn leave(_: H) -> i32 { HELD.set(None); 0 }
unsafe extern "system" fn dropped(_: H, _: H, _: u32, _: i64, effect: *mut u32) -> i32 { HELD.set(None); *effect = 0; 0 }
static DROP: Drop = Drop { query, add: count, release: count, enter, over, leave, drop: dropped };
static TARGET: &Drop = &DROP;
fn main() { unsafe {
    SetProcessDpiAwarenessContext(-4);
    CreateMutexW(null_mut(), 0, w("widbar-smooth").as_ptr());
    if GetLastError() == 183 { return; }
    let inst = GetModuleHandleW(null());
    let name = w("Shell_SecondaryTrayWnd");
    let c = Class { style: 0, wproc, a: 0, b: 0, inst, icon: null_mut(), cursor: null_mut(), brush: null_mut(), menu: null(), name: name.as_ptr() };
    RegisterClassW(&c);
    // NOREDIRECTIONBITMAP | TOPMOST | TOOLWINDOW | NOACTIVATE; POPUP | CLIPCHILDREN
    let h = CreateWindowExW(0x0820_0088, name.as_ptr(), null(), 0x8200_0000, 0, 0, 1, 1, null_mut(), null_mut(), inst, null_mut());
    if h.is_null() { return; }
    no_clicks(h); // until there is a widget
    // WidBar takes everything left of this one as free, and guesses badly without it.
    let tray = w("TrayNotifyWnd");
    RegisterClassW(&Class { name: tray.as_ptr(), ..c });
    CreateWindowExW(0, tray.as_ptr(), null(), 0x5000_0000, 0, 0, 2, 1, h, null_mut(), inst, null_mut());
    let corner = w(CORNER);
    RegisterClassW(&Class { name: corner.as_ptr(), wproc: corner_proc, ..c });
    // LAYERED instead of NOREDIRECTIONBITMAP: almost no opacity cannot be seen, but still takes clicks, none would not.
    let k = CreateWindowExW(0x0808_0088, corner.as_ptr(), null(), 0x8000_0000, 0, 0, 1, 1, null_mut(), null_mut(), inst, null_mut());
    SetLayeredWindowAttributes(k, 0, 1, 2);
    OleInitialize(null_mut());
    RegisterDragDrop(k, &raw const TARGET as H);
    tick(h);
    let mut m: Msg = std::mem::zeroed();
    while GetMessageW(&mut m, null_mut(), 0, 0) > 0 { DispatchMessageW(&m); }
} }
