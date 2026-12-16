//! Best-effort, input-transparent native mode badge. Only owns geometry and a static glyph.
use super::{Animation, Frame, GetDpiForWindow, Popup, SetWindowSubclass, RemoveWindowSubclass,
    DefSubclassProc, appearance, mode_hint_layout::{opacity, placement}, work_area};
use crate::ModuleLease;
use std::{cell::{Cell, RefCell}, rc::{Rc, Weak}, time::Instant};
use windows::{Win32::{Foundation::{E_FAIL, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::Gdi::{ClientToScreen, DeleteObject}, UI::{TextServices::*, WindowsAndMessaging::*}},
    core::{BOOL, BSTR, GUID, Result, implement, w}};

const HINT_GUID: GUID = GUID::from_u128(0xa5c5a6ac_5539_474e_94f9_990f54572f6d);
const TIMER: usize = 1;
const SUBCLASS: usize = 1;

#[derive(Default)]
pub(crate) struct ModeHint {
    current: RefCell<Option<Window>>,
    generation: Cell<u64>,
}

impl ModeHint {
    pub(crate) fn close(&self) -> u64 {
        let generation = self.generation.get().wrapping_add(1);
        self.generation.set(generation);
        // EndUIElement may reenter TSF; do not hold a RefCell borrow across it.
        drop(self.current.take());
        generation
    }

    pub(crate) fn show(&self, generation: u64, popup: &Popup, manager: &ITfUIElementMgr,
        (owner, caret): (HWND, RECT), english: bool) -> Result<()> {
        if self.generation.get() != generation { return Ok(()); }
        let Some(bounds) = foreground_client(owner).filter(|b| contains(b, &caret)) else { return Ok(()); };
        let Some(work) = work_area(&caret) else { return Ok(()); };
        let dpi = unsafe { GetDpiForWindow(owner) } as i32;
        let edges = |r: RECT| [r.left, r.top, r.right, r.bottom];
        let Some([x, y, size]) = placement(edges(caret), edges(work), dpi) else { return Ok(()); };
        let ui = Rc::new(UiState { permitted: Cell::new(true), hwnd: Cell::default() });
        let element: ITfUIElement = Element { _lease: ModuleLease::new(), ui: Rc::downgrade(&ui) }.into();
        let mut show = BOOL(1);
        let mut id = 0;
        unsafe { manager.BeginUIElement(&element, &mut show, &mut id)?; }
        let registration = Registration { manager: manager.clone(), id };
        if !show.as_bool() || !ui.permitted.get() || self.generation.get() != generation
            || foreground_client(owner) != Some(bounds) { return Ok(()); }

        let (palette, contrast) = appearance();
        let animated = !contrast && Animation::configured() != Animation::Off;
        let bitmap = popup.renderer()?.render_mode_hint(english, size, palette)?;
        let state = Rc::new(Visual { _lease: ModuleLease::new(), ui,
            registration: RefCell::new(Some(registration)), owner, bounds, animated, started: Instant::now(),
            frame: Frame { bitmap, x, y, width: size, height: size }, alpha: Cell::new(if animated { 0 } else { 255 }) });
        let still_current = || self.generation.get() == generation && foreground_client(owner) == Some(bounds);
        if !still_current() || !state.ui.permitted.get() { return Ok(()); }
        let window = Window::create(state, still_current)?;
        if self.generation.get() == generation { self.current.replace(window); }
        Ok(())
    }
}

fn contains(bounds: &RECT, caret: &RECT) -> bool {
    caret.left >= bounds.left && caret.left < bounds.right && caret.right <= bounds.right
        && caret.top >= bounds.top && caret.bottom <= bounds.bottom
}

fn foreground_client(owner: HWND) -> Option<RECT> {
    unsafe {
        if !IsWindowVisible(owner).as_bool() { return None; }
        let root = GetAncestor(owner, GA_ROOT);
        if root.0.is_null() || root != GetForegroundWindow() || IsIconic(root).as_bool() { return None; }
        let mut client = RECT::default();
        GetClientRect(owner, &mut client).ok()?;
        let mut origin = POINT::default();
        if !ClientToScreen(owner, &mut origin).as_bool() { return None; }
        Some(RECT { left: origin.x, top: origin.y,
            right: origin.x.checked_add(client.right)?, bottom: origin.y.checked_add(client.bottom)? })
    }
}

struct Registration { manager: ITfUIElementMgr, id: u32 }
impl Drop for Registration {
    fn drop(&mut self) { unsafe { let _ = self.manager.EndUIElement(self.id); } }
}

struct UiState { permitted: Cell<bool>, hwnd: Cell<Option<HWND>> }

#[implement(ITfUIElement)]
struct Element { _lease: ModuleLease, ui: Weak<UiState> }
impl ITfUIElement_Impl for Element_Impl {
    fn GetDescription(&self) -> Result<BSTR> { Ok(BSTR::from("港筆中英切換提示")) }
    fn GetGUID(&self) -> Result<GUID> { Ok(HINT_GUID) }
    fn Show(&self, show: BOOL) -> Result<()> {
        if !show.as_bool() && let Some(ui) = self.ui.upgrade() {
            ui.permitted.set(false);
            if let Some(hwnd) = ui.hwnd.get() {
                // Hide now, but let the timer end registration outside this COM callback.
                unsafe { let _ = SetWindowPos(hwnd, None, 0, 0, 0, 0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_HIDEWINDOW); }
            }
        }
        Ok(())
    }
    fn IsShown(&self) -> Result<BOOL> {
        Ok(self.ui.upgrade().and_then(|ui| ui.hwnd.get())
            .is_some_and(|h| unsafe { IsWindowVisible(h).as_bool() }).into())
    }
}

struct Visual {
    ui: Rc<UiState>,
    registration: RefCell<Option<Registration>>,
    owner: HWND,
    bounds: RECT,
    animated: bool,
    started: Instant,
    frame: Frame,
    alpha: Cell<u8>,
    _lease: ModuleLease,
}
impl Drop for Visual {
    fn drop(&mut self) { unsafe { let _ = DeleteObject(self.frame.bitmap.into()); } }
}

struct Window(Rc<UiState>);
impl Window {
    fn create(state: Rc<Visual>, still_current: impl FnOnce() -> bool) -> Result<Option<Self>> {
        unsafe {
            let frame = state.frame;
            let hwnd = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT,
                w!("STATIC"), w!(""), WS_POPUP | WS_DISABLED, frame.x, frame.y, frame.width, frame.height,
                Some(state.owner), None, None, None)?;
            // The HWND independently retains its state until WM_NCDESTROY, including if
            // the host destroys its owner window or reenters while the UI element ends.
            let data = Rc::into_raw(state.clone());
            if !SetWindowSubclass(hwnd, Some(window_proc), SUBCLASS, data as usize).as_bool() {
                drop(Rc::from_raw(data));
                let _ = DestroyWindow(hwnd);
                return Err(E_FAIL.into());
            }
            state.ui.hwnd.set(Some(hwnd));
            let window = Self(state.ui.clone());
            if SetTimer(Some(hwnd), TIMER, if state.animated { 15 } else { 50 }, None) == 0 {
                return Err(E_FAIL.into());
            }
            frame.paint(hwnd, state.alpha.get(), 0)?;
            if !still_current() || !state.ui.permitted.get() { return Ok(None); }
            SetWindowPos(hwnd, Some(HWND_TOP), 0, 0, 0, 0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_SHOWWINDOW)?;
            Ok(Some(window))
        }
    }
}
impl Drop for Window {
    fn drop(&mut self) {
        if let Some(hwnd) = self.0.hwnd.get() { unsafe { let _ = DestroyWindow(hwnd); } }
    }
}

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM, id: usize, data: usize) -> LRESULT {
    unsafe { match msg {
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_ERASEBKGND => LRESULT(1),
        WM_TIMER if w.0 == TIMER => {
            let ptr = data as *const Visual;
            Rc::increment_strong_count(ptr);
            let state = Rc::from_raw(ptr);
            let alpha = opacity(state.started.elapsed().as_millis(), state.animated);
            if let Some(alpha) = alpha.filter(|_| state.ui.permitted.get() && foreground_client(state.owner) == Some(state.bounds)) {
                if state.alpha.replace(alpha) != alpha && state.frame.paint(hwnd, alpha, 0).is_err() {
                    let _ = DestroyWindow(hwnd);
                }
            } else {
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }
        WM_NCDESTROY => {
            let state = Rc::from_raw(data as *const Visual);
            state.ui.hwnd.set(None);
            let _ = KillTimer(Some(hwnd), TIMER);
            let _ = RemoveWindowSubclass(hwnd, Some(window_proc), id);
            let result = DefSubclassProc(hwnd, msg, w, l);
            drop(state.registration.take());
            result
        }
        _ => DefSubclassProc(hwnd, msg, w, l),
    }}
}
