//! NeoWindows: hold Ctrl while dragging files, and a ring of what can be done
//! with them opens at the pointer (after KnifeLemon/Filee). Drop on a slice.
//!
//! A mouse hook on a thread of its own notices the drag; the ring is a window
//! that only takes the drop. Nothing runs while no button is held.

mod archive;
mod files;
mod ops;

use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU8, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::Duration;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, POINTL, WPARAM};
use windows::Win32::Graphics::Gdi::{CreateEllipticRgn, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint, SetWindowRgn};
use windows::Win32::System::Com::IDataObject;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Ole::{DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_NONE, IDropTarget, IDropTarget_Impl, RegisterDragDrop, RevokeDragDrop};
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_CONTROL};
use windows::Win32::UI::Shell::{QUNS_BUSY, QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState};
use windows::Win32::UI::WindowsAndMessaging::{
    CURSOR_SHOWING, CURSORINFO, GetCursorInfo, CallNextHookEx, CreateWindowExW, IDC_ARROW, LoadCursorW, WM_RBUTTONDOWN, DefWindowProcW, DestroyWindow, MSLLHOOKSTRUCT, RegisterClassExW, SW_SHOWNOACTIVATE, ShowWindow,
    WH_MOUSE_LL, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WNDCLASSEXW, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{BOOL, Ref, Result, implement, w};
use windows::Foundation::Numerics::Vector2;

use crate::config::{Rgba, Theme};
use crate::events::{AppEvent, EventSender};
use crate::i18n::{tr, trf};
use crate::layout::RectF;
use crate::render::device::RenderDevice;
use crate::render::island::IslandVisual;
use crate::taskbar::drop::dropped_files;
use crate::ui::painter::{Align, Painter, TextCache, TextStyle, draw_on};
use crate::window::keyhook::KeyHook;
pub use ops::Item;

/// The ring (DIP): the window's side, its edges, and slices on one page.
const SIDE: f32 = 340.0;
const OUTER: f32 = 164.0;
const INNER: f32 = 64.0;
const PER_PAGE: usize = 6;
/// The pointer moved this far (px) with the button held is a drag.
const DRAG: i32 = 12;
/// A ring no file reached in this time goes away again.
const UNUSED_MS: u64 = 700;
/// The drop arrives a moment after the button is let go.
const AFTER_UP_MS: u64 = 500;
/// The second ring waits this long for a click.
const PICK_MS: u64 = 30_000;

#[derive(Debug)]
pub enum News {
    /// Ctrl and a drag, at a screen point.
    Begin { x: i32, y: i32 },
    /// The button was let go.
    Up,
    /// Ring number `ring` was not used, or its drag is over.
    Unused(u64),
    Close(u64),
    /// Files reached the ring, or the pointer is on another slice.
    Changed,
    /// The wheel turned while dragging.
    Wheel(i32),
    Chosen { item: Item, files: Vec<String> },
    /// The pointer over, or a click on, the second ring (window px).
    Hover { x: i32, y: i32 },
    Click { x: i32, y: i32 },
    /// A button went down somewhere while the second ring is open (screen px).
    Press { x: i32, y: i32 },
    /// The second ring of ring `number` was left alone too long.
    Expire(u64),
    Done { ok: bool, detail: String },
}

// ---- Noticing the drag ----

static TX: OnceLock<EventSender> = OnceLock::new();
/// 0: no button, 1: held, 2: dragged with Ctrl.
static STATE: AtomicU8 = AtomicU8::new(0);
static FROM: (AtomicI32, AtomicI32) = (AtomicI32::new(0), AtomicI32::new(0));

/// The second ring is open, so clicks elsewhere matter.
static PICKING: AtomicBool = AtomicBool::new(false);

fn tell(n: News) {
    if let Some(tx) = TX.get() {
        tx.send(AppEvent::Radial(n));
    }
}

/// Not in a game: there Ctrl and a held button are crouching and firing, and a
/// window of ours must not get in the way. Games hide the pointer or take the
/// whole screen.
fn desktop_in_use() -> bool {
    let mut cursor = CURSORINFO { cbSize: size_of::<CURSORINFO>() as u32, ..Default::default() };
    let shown = unsafe { GetCursorInfo(&mut cursor) }.is_ok() && cursor.flags.0 & CURSOR_SHOWING.0 != 0;
    let full = unsafe { SHQueryUserNotificationState() }.is_ok_and(|s| s == QUNS_RUNNING_D3D_FULL_SCREEN || s == QUNS_BUSY);
    shown && !full
}

unsafe extern "system" fn hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        // SAFETY: for a mouse hook, lparam points at this for the call.
        let m = unsafe { &*(lparam.0 as *const MSLLHOOKSTRUCT) };
        if matches!(wparam.0 as u32, WM_LBUTTONDOWN | WM_RBUTTONDOWN) && PICKING.load(Ordering::Relaxed) {
            tell(News::Press { x: m.pt.x, y: m.pt.y });
        }
        match wparam.0 as u32 {
            WM_LBUTTONDOWN => {
                FROM.0.store(m.pt.x, Ordering::Relaxed);
                FROM.1.store(m.pt.y, Ordering::Relaxed);
                STATE.store(1, Ordering::Relaxed);
            }
            WM_MOUSEMOVE if STATE.load(Ordering::Relaxed) == 1 => {
                let far = (m.pt.x - FROM.0.load(Ordering::Relaxed)).abs().max((m.pt.y - FROM.1.load(Ordering::Relaxed)).abs()) > DRAG;
                if far && unsafe { GetAsyncKeyState(i32::from(VK_CONTROL.0)) } < 0 && desktop_in_use() {
                    STATE.store(2, Ordering::Relaxed);
                    tell(News::Begin { x: m.pt.x, y: m.pt.y });
                }
            }
            WM_LBUTTONUP => {
                if STATE.swap(0, Ordering::Relaxed) == 2 {
                    tell(News::Up);
                }
            }
            WM_MOUSEWHEEL if STATE.load(Ordering::Relaxed) == 2 => tell(News::Wheel(i32::from((m.mouseData >> 16) as u16 as i16))),
            _ => {}
        }
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

/// Starts noticing drags; the hook ends when this is dropped.
pub fn watch(tx: EventSender) -> Option<KeyHook> {
    let _ = TX.set(tx);
    KeyHook::start_of("radial-mouse", WH_MOUSE_LL, hook).map_err(|e| crate::log::debug(&e)).ok()
}

// ---- The ring ----

#[derive(Default)]
struct Shared {
    files: Vec<String>,
    items: Vec<Item>,
    page: usize,
    over: Option<usize>,
    /// The second ring: the slice that opened it.
    picking: Option<Item>,
    /// The window's corner (px) and its monitor's scale.
    at: (i32, i32),
    scale: f32,
}

impl Shared {
    fn pages(&self) -> usize {
        self.items.len().div_ceil(PER_PAGE).max(1)
    }

    fn shown(&self) -> &[Item] {
        let from = (self.page * PER_PAGE).min(self.items.len());
        &self.items[from..(from + PER_PAGE).min(self.items.len())]
    }

    /// The slice under a screen point.
    fn slice_at(&self, x: i32, y: i32) -> Option<usize> {
        let dip = |v: i32, corner: i32| (v - corner) as f32 / self.scale - SIDE / 2.0;
        slice(dip(x, self.at.0), dip(y, self.at.1), self.shown().len())
    }
}

/// Which of `n` slices holds a point told from the middle. The first is on top,
/// and they go clockwise.
fn slice(dx: f32, dy: f32, n: usize) -> Option<usize> {
    let far = dx.hypot(dy);
    if n == 0 || !(INNER..=OUTER + 6.0).contains(&far) {
        return None;
    }
    let step = std::f32::consts::TAU / n as f32;
    let turn = dx.atan2(-dy).rem_euclid(std::f32::consts::TAU);
    Some(((turn + step / 2.0) / step) as usize % n)
}

fn lock(s: &Mutex<Shared>) -> MutexGuard<'_, Shared> {
    s.lock().unwrap_or_else(|e| e.into_inner())
}

#[implement(IDropTarget)]
struct Target {
    shared: Arc<Mutex<Shared>>,
    ring: u64,
}

impl Target_Impl {
    fn over(&self, pt: &POINTL, effect: *mut DROPEFFECT) {
        let on = {
            let mut s = lock(&self.shared);
            let now = s.slice_at(pt.x, pt.y);
            if now != s.over {
                s.over = now;
                tell(News::Changed);
            }
            now.is_some()
        };
        // SAFETY: OLE passes a valid effect for the call (checked anyway).
        if let Some(e) = unsafe { effect.as_mut() } {
            // A copy, so the source never takes its files away.
            *e = if on && e.0 & DROPEFFECT_COPY.0 != 0 { DROPEFFECT_COPY } else { DROPEFFECT_NONE };
        }
    }
}

impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(&self, data: Ref<IDataObject>, _keys: MODIFIERKEYS_FLAGS, pt: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        let paths = data.as_ref().map(dropped_files).unwrap_or_default();
        if paths.is_empty() {
            tell(News::Close(self.ring));
        } else {
            let mut s = lock(&self.shared);
            if s.files != paths {
                s.items = ops::items(&paths);
                s.files = paths;
                s.page = 0;
                tell(News::Changed);
            }
        }
        self.over(pt, effect);
        Ok(())
    }

    fn DragOver(&self, _keys: MODIFIERKEYS_FLAGS, pt: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        self.over(pt, effect);
        Ok(())
    }

    fn DragLeave(&self) -> Result<()> {
        lock(&self.shared).over = None;
        tell(News::Changed);
        Ok(())
    }

    fn Drop(&self, _data: Ref<IDataObject>, _keys: MODIFIERKEYS_FLAGS, pt: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        self.over(pt, effect);
        let chosen = {
            let s = lock(&self.shared);
            s.over.and_then(|i| s.shown().get(i).copied()).map(|item| (item, s.files.clone()))
        };
        if let Some((item, files)) = chosen {
            if let Some(choices) = item.choices(&files) {
                // Stays, for a click.
                let mut s = lock(&self.shared);
                (s.items, s.page, s.over, s.picking) = (choices, 0, None, Some(item));
                PICKING.store(true, Ordering::Relaxed);
                later(PICK_MS, News::Expire(self.ring));
                tell(News::Changed);
                return Ok(());
            }
            tell(News::Chosen { item, files });
        }
        tell(News::Close(self.ring));
        Ok(())
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if matches!(msg, WM_MOUSEMOVE | WM_LBUTTONDOWN) {
        let (x, y) = (i32::from(lparam.0 as u16 as i16), i32::from((lparam.0 >> 16) as u16 as i16));
        tell(if msg == WM_MOUSEMOVE { News::Hover { x, y } } else { News::Click { x, y } });
        return LRESULT(0);
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

pub struct Ring {
    hwnd: HWND,
    visual: IslandVisual,
    shared: Arc<Mutex<Shared>>,
    pub number: u64,
}

impl Ring {
    /// A ring around a screen point, unseen until files reach it.
    pub fn open(dev: &RenderDevice, x: i32, y: i32, number: u64) -> Result<Ring> {
        static CLASS: std::sync::Once = std::sync::Once::new();
        let class = w!("NeoWindowsRing");
        let instance = unsafe { GetModuleHandleW(None)? };
        CLASS.call_once(|| {
            let wc = WNDCLASSEXW { cbSize: size_of::<WNDCLASSEXW>() as u32, lpfnWndProc: Some(wndproc), hInstance: instance.into(), lpszClassName: class, hCursor: unsafe { LoadCursorW(None, IDC_ARROW) }.unwrap_or_default(), ..Default::default() };
            unsafe { RegisterClassExW(&wc) };
        });
        let (mut dpi, mut dpy) = (96u32, 96u32);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        unsafe {
            let monitor = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
            let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpy);
            let _ = GetMonitorInfoW(monitor, &mut info);
        }
        let scale = dpi.max(96) as f32 / 96.0;
        let side = (SIDE * scale).round() as i32;
        // Whole on its monitor, around the pointer where there is room.
        let fit = |at: i32, low: i32, high: i32| (at - side / 2).clamp(low, (high - side).max(low));
        let at = (fit(x, info.rcWork.left, info.rcWork.right), fit(y, info.rcWork.top, info.rcWork.bottom));
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP,
                class,
                w!("NeoWindows ring"),
                WS_POPUP,
                at.0,
                at.1,
                side,
                side,
                None,
                None,
                Some(instance.into()),
                None,
            )?
        };
        let shared = Arc::new(Mutex::new(Shared { at, scale, ..Shared::default() }));
        // From here, a failure destroys the window.
        let built = (|| {
            let on = BOOL(1);
            unsafe {
                let _ = windows::Win32::Graphics::Dwm::DwmSetWindowAttribute(
                    hwnd,
                    windows::Win32::Graphics::Dwm::DWMWA_USE_HOSTBACKDROPBRUSH,
                    (&on as *const BOOL).cast(),
                    size_of::<BOOL>() as u32,
                );
                // Round: the corners stay the windows' underneath.
                SetWindowRgn(hwnd, Some(CreateEllipticRgn(0, 0, side, side)), false);
            }
            let visual = IslandVisual::new(dev, hwnd)?;
            let target: IDropTarget = Target { shared: shared.clone(), ring: number }.into();
            unsafe {
                RegisterDragDrop(hwnd, &target)?;
                let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            }
            Ok::<_, windows::core::Error>(visual)
        })();
        match built {
            Ok(visual) => Ok(Ring { hwnd, visual, shared, number }),
            Err(e) => {
                unsafe {
                    let _ = DestroyWindow(hwnd);
                }
                Err(e)
            }
        }
    }

    pub fn used(&self) -> bool {
        !lock(&self.shared).files.is_empty()
    }

    /// Waiting for a click on the second ring.
    pub fn picking(&self) -> bool {
        lock(&self.shared).picking.is_some()
    }

    /// Lights the slice under a window point; true when that changed.
    pub fn hover(&self, x: i32, y: i32) -> bool {
        let mut s = lock(&self.shared);
        if s.picking.is_none() {
            return false;
        }
        let now = s.slice_at(s.at.0 + x, s.at.1 + y);
        let changed = now != s.over;
        s.over = now;
        changed
    }

    /// What a click at a window point chose. `Err` for the middle, which gives up.
    pub fn click(&self, x: i32, y: i32) -> std::result::Result<Option<(Item, Vec<String>)>, ()> {
        let s = lock(&self.shared);
        if s.picking.is_none() {
            return Ok(None);
        }
        let middle = SIDE / 2.0 * s.scale;
        if (x as f32 - middle).hypot(y as f32 - middle) < INNER * s.scale {
            return Err(());
        }
        Ok(s.slice_at(s.at.0 + x, s.at.1 + y).and_then(|i| s.shown().get(i).copied()).map(|item| (item, s.files.clone())))
    }

    /// Whether a screen point is on the ring.
    pub fn holds(&self, x: i32, y: i32) -> bool {
        let s = lock(&self.shared);
        let middle = SIDE / 2.0 * s.scale;
        ((x - s.at.0) as f32 - middle).hypot((y - s.at.1) as f32 - middle) <= middle
    }

    /// The next or previous page of slices.
    pub fn turn(&self, delta: i32) {
        let mut s = lock(&self.shared);
        let pages = s.pages();
        s.page = (s.page + if delta < 0 { 1 } else { pages - 1 }) % pages;
        s.over = None;
    }

    pub fn draw(&mut self, dev: &RenderDevice, text: &TextCache, theme: &Theme) -> Result<()> {
        let s = lock(&self.shared);
        if s.files.is_empty() {
            return Ok(());
        }
        let px = SIDE * s.scale;
        self.visual.set_theme(theme)?;
        self.visual.resize_content(dev, px, px)?;
        let size = Vector2 { x: px, y: px };
        self.visual.set_shape(size, Vector2 { x: 0.0, y: 0.0 }, px / 2.0, None, 0.0, false)?;
        draw_on(self.visual.content_surface(), &dev.dwrite, text, theme, s.scale, |p| paint(p, &s))
    }
}

impl Drop for Ring {
    fn drop(&mut self) {
        PICKING.store(false, Ordering::Relaxed);
        unsafe {
            let _ = RevokeDragDrop(self.hwnd);
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

fn faint(c: Rgba, a: u8) -> Rgba {
    Rgba(c.0, c.1, c.2, a)
}

/// The point `far` from the middle at `turn` (0 is up, clockwise).
fn point(far: f32, turn: f32) -> Vector2 {
    Vector2 { x: SIDE / 2.0 + far * turn.sin(), y: SIDE / 2.0 - far * turn.cos() }
}

fn paint(p: &mut Painter, s: &Shared) {
    let theme = p.theme.clone();
    let shown = s.shown();
    let step = std::f32::consts::TAU / shown.len().max(1) as f32;
    for (i, item) in shown.iter().enumerate() {
        let on = s.over == Some(i);
        let middle = i as f32 * step;
        // The same gap at both edges.
        let edge = |far: f32, side: f32| middle + side * (step / 2.0 - 3.0 / far);
        const STEPS: usize = 24;
        let arc = |far: f32, from: f32, to: f32| (0..=STEPS).map(move |k| point(far, from + (to - from) * k as f32 / STEPS as f32));
        let mut shape: Vec<Vector2> = arc(OUTER - 6.0, edge(OUTER, -1.0), edge(OUTER, 1.0)).collect();
        shape.extend(arc(INNER + 6.0, edge(INNER, 1.0), edge(INNER, -1.0)));
        p.fill_polygon(&shape, if on { faint(theme.accent, 0x88) } else { faint(theme.text, 0x16) });
        let c = point((OUTER + INNER) / 2.0, middle);
        p.icon(item.glyph(), RectF { x: c.x - 30.0, y: c.y - 28.0, w: 60.0, h: 28.0 }, 22.0, theme.text);
        let label = TextStyle { size: 12.0, weight: 600, color: theme.text, align: Align::Center, ..TextStyle::default() };
        p.text(item.label(), RectF { x: c.x - 44.0, y: c.y + 4.0, w: 88.0, h: 18.0 }, &label);
    }
    let name = match s.files.as_slice() {
        [one] => std::path::Path::new(one).file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned()),
        many => trf("{} files", &[&many.len()]),
    };
    let small = TextStyle { size: 11.0, color: theme.text, align: Align::Center, ..TextStyle::default() };
    let mid = SIDE / 2.0;
    p.text(&name, RectF { x: mid - 52.0, y: mid - 17.0, w: 104.0, h: 17.0 }, &small);
    let more = if let Some(from) = s.picking {
        from.label().to_string()
    } else if s.pages() > 1 { format!("{} {}/{}", tr("Wheel: more"), s.page + 1, s.pages()) } else { String::new() };
    p.text(&more, RectF { x: mid - 56.0, y: mid + 3.0, w: 112.0, h: 16.0 }, &TextStyle { size: 10.0, color: theme.subtext, ..small });
}

/// Sends `news` after a while.
fn later(ms: u64, news: News) {
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(ms));
        tell(news);
    });
}

pub fn unused_later(ring: u64) {
    later(UNUSED_MS, News::Unused(ring));
}

pub fn close_later(ring: u64) {
    later(AFTER_UP_MS, News::Close(ring));
}

/// Does what was chosen, off the UI thread.
pub fn start(item: Item, paths: Vec<String>) {
    crate::net::spawn("radial", move || {
        let (ok, detail) = ops::told(&ops::run(item, &paths));
        tell(News::Done { ok, detail });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slices_go_clockwise_from_the_top() {
        assert_eq!(slice(0.0, -100.0, 6), Some(0));
        assert_eq!(slice(100.0, 0.0, 4), Some(1));
        assert_eq!(slice(0.0, 100.0, 4), Some(2));
        assert_eq!(slice(-100.0, 0.0, 4), Some(3));
        assert_eq!(slice(0.0, -10.0, 6), None);
        assert_eq!(slice(0.0, -300.0, 6), None);
    }
}
