use crate::state::{PAGE_SIZE, Preview};
use std::{cell::{Cell, RefCell}, ffi::c_void, rc::Rc, time::Instant};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, PCWSTR, Result, w};
#[cfg(test)]
mod glyph;
mod surface;
mod animation;
mod glass;
#[cfg(test)]
mod probe;
#[cfg(test)]
mod glass_lab;
use animation::Animation;

#[cfg(feature="trial")]
pub(crate) const PREFERENCES: PCWSTR = w!(r"Software\HKStrokeTrial");
#[cfg(not(feature="trial"))]
pub(crate) const PREFERENCES: PCWSTR = w!(r"Software\HKStrokeSandboxTest");
const PERSONALIZE: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
#[link(name = "advapi32")]
unsafe extern "system" {
    fn RegGetValueW(key: isize, sub: PCWSTR, name: PCWSTR, flags: u32, kind: *mut u32, data: *mut c_void, bytes: *mut u32) -> i32;
}
#[link(name = "user32")]
unsafe extern "system" { fn GetDpiForWindow(hwnd: HWND) -> u32; }

type TrayProc=unsafe extern "system" fn(HWND,u32,WPARAM,LPARAM,usize,usize)->LRESULT;
#[link(name = "comctl32", kind = "raw-dylib")]
unsafe extern "system" {
    fn SetWindowSubclass(hwnd: HWND, proc: Option<TrayProc>, id: usize, data: usize) -> BOOL;
    fn RemoveWindowSubclass(hwnd: HWND, proc: Option<TrayProc>, id: usize) -> BOOL;
    fn DefSubclassProc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT;
}

pub(crate) fn user_dword(path: PCWSTR, name: PCWSTR) -> Option<u32> {
    read_user_dword(path,name).ok()
}

pub(crate) fn read_user_dword(path: PCWSTR, name: PCWSTR) -> std::result::Result<u32,i32> {
    let (mut value, mut size) = (0u32, 4u32);
    let rc = unsafe { RegGetValueW(0x80000001u32 as i32 as isize, path, name, 0x10, std::ptr::null_mut(), (&mut value as *mut u32).cast(), &mut size) };
    if rc != 0 {Err(rc)} else if size != 4 {Err(13)} else {Ok(value)}
}

#[derive(Clone, Copy)]
struct Palette { bg: COLORREF, line: COLORREF, ink: COLORREF, muted: COLORREF, pick: COLORREF, on_pick: COLORREF }
const fn rgb(r: u32, g: u32, b: u32) -> COLORREF { COLORREF(r | (g << 8) | (b << 16)) }
const LIGHT: Palette = Palette { bg: rgb(251,251,252), line: rgb(219,220,224), ink: rgb(27,28,32), muted: rgb(75,78,85), pick: rgb(18,98,216), on_pick: rgb(255,255,255) };
const DARK: Palette = Palette { bg: rgb(37,38,42), line: rgb(68,70,76), ink: rgb(244,244,247), muted: rgb(213,214,219), pick: rgb(18,98,216), on_pick: rgb(255,255,255) };

#[repr(C)]
struct Contrast { size: u32, flags: u32, scheme: *mut u16 }
fn appearance() -> (Palette,bool) {
    let size = std::mem::size_of::<Contrast>() as u32;
    let mut hc = Contrast { size, flags: 0, scheme: std::ptr::null_mut() };
    if unsafe { SystemParametersInfoW(SPI_GETHIGHCONTRAST, size, Some((&mut hc as *mut Contrast).cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) }.is_ok() && hc.flags & 1 != 0 {
        let color = |id| COLORREF(unsafe { GetSysColor(id) });
        return (Palette { bg: color(COLOR_WINDOW), line: color(COLOR_WINDOWTEXT), ink: color(COLOR_WINDOWTEXT), muted: color(COLOR_WINDOWTEXT), pick: color(COLOR_HIGHLIGHT), on_pick: color(COLOR_HIGHLIGHTTEXT) },true);
    }
    let dark=match user_dword(PREFERENCES, w!("Appearance")) {
        Some(1) => false,
        Some(2) => true,
        _ => user_dword(PERSONALIZE, w!("AppsUseLightTheme")) == Some(0),
    };
    (if dark {DARK} else {LIGHT},false)
}

fn position(anchor: RECT, work: RECT, width: i32, height: i32) -> (i32, i32) {
    let x = anchor.left.clamp(work.left, (work.right - width).max(work.left));
    let below = anchor.bottom + 4;
    let y = if below + height <= work.bottom { below } else { anchor.top - height - 4 };
    (x, y.clamp(work.top, (work.bottom - height).max(work.top)))
}
fn rect(left:i32, top:i32, right:i32, bottom:i32) -> RECT { RECT {left,top,right,bottom} }
fn work_area(anchor: &RECT) -> Option<RECT> {
    let mut info=MONITORINFO { cbSize:std::mem::size_of::<MONITORINFO>() as u32,..Default::default() };
    unsafe { GetMonitorInfoW(MonitorFromRect(anchor,MONITOR_DEFAULTTONEAREST),&mut info) }.as_bool().then_some(info.rcWork)
}
#[cfg(test)]
fn named_font(face:&str,height: i32) -> HFONT {
    let mut spec = LOGFONTW { lfHeight: -height, lfCharSet: DEFAULT_CHARSET, lfQuality: ANTIALIASED_QUALITY, ..Default::default() };
    for (slot, ch) in spec.lfFaceName.iter_mut().zip(face.encode_utf16()) { *slot = ch; }
    unsafe { CreateFontIndirectW(&spec) }
}
#[cfg(test)]
fn font(height:i32) -> HFONT { named_font("Microsoft JhengHei UI",height) }

#[derive(Clone,Copy)]
struct Options { info:bool, size:i32 }
const PAGER_WIDTH:i32=24;
impl Options {
    fn current()->Self {
        let info=user_dword(PREFERENCES,w!("Style"))==Some(1);
        let size=user_dword(PREFERENCES,w!("FontSize")).filter(|size|(16..=32).contains(size)).unwrap_or(22) as i32;
        Self {info,size}
    }
    fn row_top(self)->i32 { if self.info {26}else{0} }
    fn height(self)->i32 {self.row_top()+self.size+if self.info {26}else{16}}
    fn width(self, n:usize)->i32 {
        if self.info {(self.size+23)*n.max(4) as i32+14+PAGER_WIDTH}
        else {(self.size+21)*n.max(1) as i32+12+PAGER_WIDTH}
    }
    #[cfg(test)]
    const INFO:Self=Self{info:true,size:22};
}
#[cfg(test)]
fn render(_: HWND, value:&Preview, width:i32, height:i32, dpi:i32, palette:Palette, options:Options)->Option<HBITMAP> {
    surface::Renderer::new().ok()?.render(value,width,height,dpi,palette,options,None).ok()
}

#[derive(Clone, Copy)]
struct Motion { owner: HWND, owner_bounds: RECT, anchor: RECT, reserved_width: i32, height: i32 }
impl Motion {
    fn follow_owner(&mut self,bounds:RECT) {
        let dx=bounds.left-self.owner_bounds.left;
        let dy=bounds.top-self.owner_bounds.top;
        self.owner_bounds=bounds;
        let a=self.anchor;
        self.anchor=rect(a.left+dx,a.top+dy,a.right+dx,a.bottom+dy);
    }
}
#[derive(Clone,Copy)]
struct Frame { bitmap:HBITMAP, x:i32, y:i32, width:i32, height:i32 }
#[derive(Clone,Copy)]
struct Transition { started:Instant, style:Animation, enter:bool, from:(u8,i32), towards:i32 }
#[derive(Default)]
struct PaintState {
    motion:Cell<Option<Motion>>, destroyed:Cell<bool>, frame:Cell<Option<Frame>>,
    transition:Cell<Option<Transition>>, displayed:Cell<Option<(u8,i32)>>, towards:Cell<i32>,
    backdrop:RefCell<Option<glass::Backdrop>>,
}
impl PaintState {
    fn sync_plate(&self,hwnd:HWND,frame:Frame,alpha:u8,offset:i32) {
        if let Some(plate)=self.backdrop.borrow().as_ref(){
            if alpha>=244 {plate.place(hwnd,frame,offset);}else{plate.hide();}
        }
    }
    fn discard_frame(&self) {
        if let Some(frame)=self.frame.take(){unsafe {let _=DeleteObject(frame.bitmap.into());}}
    }
}
impl Drop for PaintState {fn drop(&mut self){self.discard_frame();}}
struct CandidateWindow { owner: HWND, hwnd: HWND, paint: Rc<PaintState>, renderer: Rc<surface::Renderer> }
const TRAY_SUBCLASS:usize=1;
const TRAY_TIMER:usize=1;
const ANIMATION_TIMER:usize=2;
unsafe extern "system" fn tray_paint(hwnd:HWND,msg:u32,w:WPARAM,l:LPARAM,id:usize,ptr:usize)->LRESULT {
    // The CandidateWindow retains the state until its subclass is removed or its HWND destroyed.
    let state=unsafe {&*(ptr as *const PaintState)};
    unsafe {match msg {
        WM_ERASEBKGND=>LRESULT(1),
        WM_NCHITTEST=>LRESULT(HTTRANSPARENT as isize),
        WM_NCDESTROY=>{
            state.destroyed.set(true);
            let _=KillTimer(Some(hwnd),TRAY_TIMER);
            let _=KillTimer(Some(hwnd),ANIMATION_TIMER);
            state.transition.set(None);
            state.discard_frame();
            state.backdrop.borrow_mut().take();
            let _=RemoveWindowSubclass(hwnd,Some(tray_paint),id);
            DefSubclassProc(hwnd,msg,w,l)
        },
        WM_TIMER if w.0==ANIMATION_TIMER=>{
            if let Some(t)=state.transition.get(){
                let elapsed=t.started.elapsed().as_millis().min(u128::from(u64::MAX)) as u64;
                let (alpha,offset,done)=t.style.sample(t.enter,elapsed,t.from,t.towards);
                if done && !t.enter {let _=DestroyWindow(hwnd);return LRESULT(0);}
                if let Some(frame)=state.frame.get(){
                    if frame.paint(hwnd,alpha,offset).is_ok(){state.displayed.set(Some((alpha,offset)));state.sync_plate(hwnd,frame,alpha,offset);}
                    else {let _=DestroyWindow(hwnd);return LRESULT(0);}
                }
                if done {state.transition.set(None);let _=KillTimer(Some(hwnd),ANIMATION_TIMER);}
            }
            LRESULT(0)
        },
        WM_TIMER if w.0==TRAY_TIMER=>{
            if let Some(mut motion)=state.motion.get() {
                let mut bounds=RECT::default();
                if GetWindowRect(motion.owner,&mut bounds).is_ok() {
                    let dx=bounds.left-motion.owner_bounds.left;
                    let dy=bounds.top-motion.owner_bounds.top;
                    if dx!=0 || dy!=0 {
                        motion.follow_owner(bounds);
                        state.motion.set(Some(motion));
                        if let Some(work)=work_area(&motion.anchor) {
                            let (x,y)=position(motion.anchor,work,motion.reserved_width,motion.height);
                            if let Some(mut frame)=state.frame.get(){
                                frame.x=x;frame.y=y;state.frame.set(Some(frame));
                                if let Some((alpha,offset))=state.displayed.get(){state.sync_plate(hwnd,frame,alpha,offset);}
                            }
                            let offset=state.displayed.get().map_or(0,|(_,offset)|offset);
                            let _=SetWindowPos(hwnd,None,x,y+offset,0,0,SWP_NOACTIVATE|SWP_NOZORDER|SWP_NOSIZE|SWP_NOOWNERZORDER);
                        }
                    }
                }
            }
            LRESULT(0)
        },
        _=>DefSubclassProc(hwnd,msg,w,l),
    }}
}
impl CandidateWindow {
    fn attach(&self)->Result<()> {
        unsafe {
            if !SetWindowSubclass(self.hwnd,Some(tray_paint),TRAY_SUBCLASS,Rc::as_ptr(&self.paint) as usize).as_bool() {
                return Err(windows::Win32::Foundation::E_FAIL.into());
            }
            let _=SetTimer(Some(self.hwnd),TRAY_TIMER,50,None);
        }
        Ok(())
    }
    fn present(&self, frame:Frame, created:bool, style:Animation, towards:i32)->Result<()> {
        let state=&self.paint;
        state.discard_frame();
        state.frame.set(Some(frame));
        state.towards.set(towards);
        let mut current=state.displayed.get().unwrap_or((255,0));
        if created && style!=Animation::Off {
            current=if style==Animation::Pop{(225,towards)}else{(72,0)};
            if unsafe {SetTimer(Some(self.hwnd),ANIMATION_TIMER,15,None)}!=0 {
                state.transition.set(Some(Transition {started:Instant::now(),style,enter:true,from:current,towards}));
            }else{current=(255,0);}
        }else if style==Animation::Off {
            state.transition.set(None);
            unsafe {let _=KillTimer(Some(self.hwnd),ANIMATION_TIMER);}
            current=(255,0);
        }
        frame.paint(self.hwnd,current.0,current.1)?;
        state.displayed.set(Some(current));
        Ok(())
    }
}
impl Frame {
    fn paint(self,hwnd:HWND,alpha:u8,offset:i32)->Result<()> {
        unsafe {
            let dc=CreateCompatibleDC(None);
            if dc.is_invalid(){return Err(windows::Win32::Foundation::E_FAIL.into());}
            let old=SelectObject(dc,self.bitmap.into());
            let result=if old.is_invalid(){Err(windows::Win32::Foundation::E_FAIL.into())} else {
                let result=UpdateLayeredWindow(hwnd,None,Some(&POINT {x:self.x,y:self.y+offset}),Some(&SIZE {cx:self.width,cy:self.height}),Some(dc),Some(&POINT {x:0,y:0}),COLORREF(0),Some(&BLENDFUNCTION {BlendOp:AC_SRC_OVER as u8,BlendFlags:0,SourceConstantAlpha:alpha,AlphaFormat:AC_SRC_ALPHA as u8}),ULW_ALPHA);
                SelectObject(dc,old);
                result
            };
            let _=DeleteDC(dc);
            result
        }
    }
}
impl Drop for CandidateWindow {
    fn drop(&mut self) { unsafe {
        if !self.paint.destroyed.get() {
            let _=KillTimer(Some(self.hwnd),TRAY_TIMER);
            let _=KillTimer(Some(self.hwnd),ANIMATION_TIMER);
            let _=RemoveWindowSubclass(self.hwnd,Some(tray_paint),TRAY_SUBCLASS);
            let _=DestroyWindow(self.hwnd);
            self.paint.destroyed.set(true);
            self.paint.discard_frame();
            self.paint.backdrop.borrow_mut().take();
        }
    } }
}
#[derive(Default)]
pub struct Popup { handles: RefCell<Option<CandidateWindow>>, renderer:RefCell<Option<Rc<surface::Renderer>>> }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum GlassMaterial { Soft, Clear }
impl GlassMaterial {
    fn from_saved(value:Option<u32>) -> Self { if value==Some(1){Self::Clear}else{Self::Soft} }
    fn opacity(self) -> f32 { match self { Self::Soft=>0.29, Self::Clear=>0.14 } }
}

impl Popup {
    pub fn close(&self) { let old = self.handles.take(); drop(old); }
    pub fn last_origin(&self)->Option<(HWND,RECT)> {
        let slot=self.handles.borrow();
        let window=slot.as_ref()?;
        if window.paint.destroyed.get(){return None;}
        window.paint.motion.get().map(|m|(m.owner,m.anchor))
    }
    pub fn dismiss(&self) { self.dismiss_with(Animation::configured()); }
    fn dismiss_with(&self,style:Animation) {
        if style!=Animation::Off {
            let slot=self.handles.borrow();
            if let Some(window)=slot.as_ref().filter(|w|!w.paint.destroyed.get()) {
                let state=&window.paint;
                if state.transition.get().is_some_and(|t|!t.enter){return;}
                if let Some(from)=state.displayed.get()
                    && unsafe {SetTimer(Some(window.hwnd),ANIMATION_TIMER,15,None)}!=0 {
                    state.transition.set(Some(Transition {started:Instant::now(),style,enter:false,from,towards:state.towards.get()}));
                    return;
                }
            }
        }
        self.close();
    }
    pub fn show(&self, owner:HWND, anchor:RECT, value:&Preview) -> Result<()> {
        let glass=(user_dword(PREFERENCES,w!("Glass"))==Some(1)).then(|| {
            GlassMaterial::from_saved(user_dword(PREFERENCES,w!("GlassMaterial")))
        });
        self.show_material(owner,anchor,value,Animation::configured(),glass)
    }
    #[cfg(test)]
    fn show_with(&self, owner:HWND, anchor:RECT, value:&Preview, style:Animation) -> Result<()> {
        self.show_material(owner,anchor,value,style,None)
    }
    fn show_material(&self, owner:HWND, anchor:RECT, value:&Preview, style:Animation, glass_choice:Option<GlassMaterial>) -> Result<()> {
        if !unsafe { IsWindow(Some(owner)) }.as_bool() { self.close(); return Ok(()); }
        let (reuse,interrupt,previous)=self.handles.borrow().as_ref().map_or((false,false,None),|w| {
            let active=w.owner==owner && !w.paint.destroyed.get();
            let exiting=w.paint.transition.get().is_some_and(|t|!t.enter);
            let reuse=active && !exiting;
            (reuse,active && exiting,reuse.then(||w.paint.motion.get()).flatten())
        });
        let dpi=unsafe { GetDpiForWindow(owner) }.clamp(96,384) as i32;
        let options=Options::current();
        let mut bounds=RECT::default();
        let has_bounds=unsafe {GetWindowRect(owner,&mut bounds)}.is_ok();
        let mut leading_edge=anchor;
        leading_edge.left-=if options.info {0}else{15*dpi/96};
        let mut motion=previous.unwrap_or(Motion{owner,owner_bounds:bounds,anchor:leading_edge,reserved_width:0,height:0});
        if has_bounds && previous.is_some(){motion.follow_owner(bounds);}
        let Some(work)=work_area(&motion.anchor) else {self.close();return Ok(());};
        let width=(options.width(value.candidates.len().max(if value.candidates.is_empty(){4}else{1}))*dpi/96).min(work.right-work.left);
        let height=(options.height()*dpi/96).min(work.bottom-work.top);
        if width<32 || height<32 { self.close(); return Ok(()); }
        let max_width=(options.width(PAGE_SIZE)*dpi/96).min(work.right-work.left);
        let (x,y)=position(motion.anchor,work,max_width,height);
        if !reuse {
            self.close();
            let renderer={
                let mut slot=self.renderer.borrow_mut();
                if slot.is_none(){*slot=Some(Rc::new(surface::Renderer::new()?));}
                Rc::clone(slot.as_ref().expect("renderer initialized"))
            };
            let hwnd=unsafe { CreateWindowExW(WS_EX_TOOLWINDOW|WS_EX_NOACTIVATE|WS_EX_LAYERED|WS_EX_TRANSPARENT,w!("STATIC"),w!(""),
                WS_POPUP|WS_DISABLED,x,y,width,height,Some(owner),None,None,None)? };
            let window=CandidateWindow {owner,hwnd,paint:Rc::default(),renderer};
            window.attach()?;
            self.handles.replace(Some(window));
        }
        let slot=self.handles.borrow();
        let window=slot.as_ref().expect("popup initialized");
        let hwnd=window.hwnd;
        let (palette,contrast)=appearance();
        let material=glass_choice.is_some() && !contrast && user_dword(PERSONALIZE,w!("EnableTransparency"))==Some(1)
            && unsafe {GetSystemMetrics(SM_REMOTESESSION)}==0;
        let glass={
            let mut plate=window.paint.backdrop.borrow_mut();
            if !material || plate.as_ref().is_some_and(|p|p.tint!=palette.bg){*plate=None;}
            if material && plate.is_none(){*plate=glass::Backdrop::create(owner,palette.bg);}
            plate.is_some()
        };
        let image=window.renderer.render(value,width,height,dpi,palette,options,glass_choice.filter(|_| glass))?;
        let towards=if y<motion.anchor.top {6*dpi/96}else{-6*dpi/96};
        let frame=Frame {bitmap:image,x,y,width,height};
        window.present(frame,!reuse,if interrupt{Animation::Off}else{style},towards)?;
        motion.reserved_width=max_width;
        motion.height=height;
        window.paint.motion.set(Some(motion));
        unsafe { SetWindowPos(hwnd,Some(HWND_TOP),0,0,0,0,SWP_NOMOVE|SWP_NOSIZE|SWP_NOACTIVATE|SWP_SHOWWINDOW|SWP_NOOWNERZORDER)?; }
        if let Some((alpha,offset))=window.paint.displayed.get(){window.paint.sync_plate(hwnd,frame,alpha,offset);}
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn owner() -> Result<HWND> { unsafe { CreateWindowExW(WS_EX_NOACTIVATE,w!("STATIC"),w!(""),WS_POPUP|WS_VISIBLE,30,20,240,120,None,None,None,None) } }
    fn example() -> Preview { Preview {strokes:"丨乛一丨".into(),candidates:"中嘢畀喎啱囉同嗎嗮".chars().collect(),page:1,pages:2} }
    const ANCHOR: RECT=RECT {left:60,top:30,right:61,bottom:50};
    #[test]
    fn glass_material_decodes_saved_choice_and_defaults_to_soft() {
        for n in [None,Some(0),Some(2),Some(u32::MAX)] {assert_eq!(GlassMaterial::from_saved(n),GlassMaterial::Soft);}
        assert_eq!(GlassMaterial::from_saved(Some(1)),GlassMaterial::Clear);
    }
    #[test]
    fn candidate_stays_on_first_anchor_when_host_reports_a_shifted_caret() -> Result<()> {
        let owner=owner()?;
        let popup=Popup::default();
        let result=(|| -> Result<()> {
            popup.show_with(owner,ANCHOR,&example(),Animation::Off)?;
            let first=popup.handles.borrow().as_ref().unwrap().paint.frame.get().unwrap();
            let later=rect(ANCHOR.left+95,ANCHOR.top+28,ANCHOR.right+95,ANCHOR.bottom+28);
            popup.show_with(owner,later,&example(),Animation::Off)?;
            let second=popup.handles.borrow().as_ref().unwrap().paint.frame.get().unwrap();
            assert_eq!((second.x,second.y),(first.x,first.y));
            popup.close();
            popup.show_with(owner,later,&example(),Animation::Off)?;
            let restarted=popup.handles.borrow().as_ref().unwrap().paint.frame.get().unwrap();
            assert_ne!((restarted.x,restarted.y),(first.x,first.y));
            Ok(())
        })();
        popup.close();
        unsafe {DestroyWindow(owner)?;}
        result
    }

    #[test]
    fn animated_dismiss_allows_immediate_reopen_and_focus_cleanup() -> Result<()> {
        let owner=owner()?;
        let popup=Popup::default();
        let result=(|| -> Result<()> {
            popup.show(owner,ANCHOR,&example())?;
            let old=popup.handles.borrow().as_ref().unwrap().hwnd;
            popup.dismiss_with(Animation::Fade);
            assert!(unsafe {IsWindow(Some(old))}.as_bool(),"dismiss should leave a visual exit frame");
            popup.show(owner,ANCHOR,&example())?;
            let new=popup.handles.borrow().as_ref().unwrap().hwnd;
            assert!(!unsafe {IsWindow(Some(old))}.as_bool());
            assert!(unsafe {IsWindowVisible(new)}.as_bool());
            popup.close();
            assert!(!unsafe {IsWindow(Some(new))}.as_bool());
            Ok(())
        })();
        unsafe {DestroyWindow(owner)?;}
        result
    }


    #[test]
    fn window_timer_paints_both_entry_and_exit_and_leaves_off_immediate() -> Result<()> {
        let owner=owner()?;
        let popup=Popup::default();
        let result=(|| -> Result<()> {
            for style in [Animation::Fade,Animation::Pop,Animation::Off] {
                popup.show_with(owner,ANCHOR,&example(),style)?;
                let (hwnd,state)={let slot=popup.handles.borrow();let win=slot.as_ref().unwrap();(win.hwnd,Rc::clone(&win.paint))};
                let initial=state.displayed.get().unwrap();
                assert_eq!(initial.1!=0,style==Animation::Pop);
                assert_eq!(initial.0==255,style==Animation::Off);
                if let Some(start)=state.transition.get() {
                    popup.show_with(owner,ANCHOR,&example(),style)?;
                    assert_eq!(state.transition.get().unwrap().started,start.started,"refresh restarted motion");
                }
                let drain=|ms:u64| {
                    let until=Instant::now()+std::time::Duration::from_millis(ms);
                    while Instant::now()<until {
                        unsafe {
                            let mut msg=MSG::default();
                            while PeekMessageW(&mut msg,Some(hwnd),WM_TIMER,WM_TIMER,PM_REMOVE).as_bool(){DispatchMessageW(&msg);}
                        }
                        std::thread::sleep(std::time::Duration::from_millis(3));
                    }
                };
                if style!=Animation::Off {
                    drain(185);
                    assert_eq!(state.displayed.get(),Some((255,0)));
                    assert!(state.transition.get().is_none());
                }
                popup.dismiss_with(style);
                if style!=Animation::Off {
                    // Sample the middle frame deterministically; the real timer must still clean up.
                    let mut transition=state.transition.get().unwrap();
                    transition.started=Instant::now()-std::time::Duration::from_millis(32);
                    state.transition.set(Some(transition));
                    unsafe {SendMessageW(hwnd,WM_TIMER,Some(WPARAM(ANIMATION_TIMER)),None);}
                    let (alpha,offset)=state.displayed.get().unwrap();
                    assert!(alpha<255 && alpha>0);
                    assert_eq!(offset!=0,style==Animation::Pop);
                    drain(125);
                    assert!(state.frame.get().is_none());
                }
                assert!(!unsafe {IsWindow(Some(hwnd))}.as_bool());
            }
            Ok(())
        })();
        popup.close();
        unsafe {DestroyWindow(owner)?;}
        result
    }

    #[test]
    #[ignore = "Run manually to compare host and guest paint timings"]
    fn candidate_paint_latency_probe() -> Result<()> {
        let owner=owner()?;
        let result=(|| -> Result<()> {
            let popup=Popup::default();
            let first=example();
            let mut second=example();
            second.candidates.rotate_left(1);
            let start=Instant::now();
            popup.show_with(owner,ANCHOR,&first,Animation::Off)?;
            let cold_us=start.elapsed().as_micros();
            let hwnd=popup.handles.borrow().as_ref().unwrap().hwnd;
            let frame=popup.handles.borrow().as_ref().unwrap().paint.frame.get().unwrap();
            let mut update_us=Vec::new();
            for i in 0..103 {
                let start=Instant::now();
                popup.show_with(owner,ANCHOR,if i%2==0{&second}else{&first},Animation::Off)?;
                if i>=3 { update_us.push(start.elapsed().as_micros()); }
            }
            assert_eq!(popup.handles.borrow().as_ref().unwrap().hwnd,hwnd);
            update_us.sort_unstable();
            println!("samples={} tray={}x{} cold_us={} median_us={} p95_us={} max_us={}",update_us.len(),frame.width,frame.height,cold_us,update_us[49],update_us[94],update_us[99]);
            Ok(())
        })();
        unsafe {DestroyWindow(owner)?;}
        result
    }

    #[test]
    fn candidate_window_displays_a_custom_drawn_horizontal_strip() -> Result<()> {
        let owner=owner()?; let popup=Popup::default();
        let result=popup.show(owner,ANCHOR,&example());
        let painted=popup.handles.borrow().as_ref().map(|window| unsafe {IsWindowVisible(window.hwnd)}.as_bool());
        popup.close(); unsafe { DestroyWindow(owner)?; }
        result?;
        assert_eq!(painted,Some(true),"the tray must paint its numbered candidates");
        Ok(())
    }
    #[test]
    fn visible_candidate_window_uses_a_font_that_contains_its_chinese_glyphs() -> Result<()> {
        let owner=owner()?; let popup=Popup::default();
        let result=(|| -> Result<_> {
            popup.show(owner,ANCHOR,&example())?;
            let window=popup.handles.borrow().as_ref().expect("candidate was created").hwnd;
            let visible=unsafe { IsWindowVisible(window) }.as_bool();
            let cjk:Vec<u16>="丨乛一丿丶中冇".encode_utf16().collect();
            let mut glyphs=[0xffff;7];
            let count=unsafe {
                let dc=CreateCompatibleDC(None); let f=font(23);
                let previous=SelectObject(dc,f.into());
                let count=GetGlyphIndicesW(dc,PCWSTR(cjk.as_ptr()),cjk.len() as i32,glyphs.as_mut_ptr(),GGI_MARK_NONEXISTING_GLYPHS);
                SelectObject(dc,previous); let _=DeleteObject(f.into()); let _=DeleteDC(dc); count
            };
            Ok((visible,count,glyphs))
        })();
        popup.close(); unsafe { DestroyWindow(owner)?; }
        let (visible,count,glyphs)=result?;
        assert!(visible); assert_eq!(count,glyphs.len() as u32); assert!(!glyphs.contains(&0xffff),"missing candidate glyphs: {glyphs:?}");
        Ok(())
    }
    #[test]
    fn candidate_window_stays_on_the_caret_monitor_and_flips_above() {
        assert_eq!(position(rect(-65,680,-64,700),rect(-1200,0,0,720),420,56),(-420,620));
    }

    #[test]
    fn both_themes_paint_background_and_highlight_only_the_first_cell() -> Result<()> {
        let owner=owner()?;
        let dc=unsafe { CreateCompatibleDC(None) };
        let mut samples=Vec::new();
        for palette in [LIGHT,DARK] {
            let image=render(owner,&example(),401,74,96,palette,Options::INFO).expect("bitmap rendered");
            unsafe {
                let old=SelectObject(dc,image.into());
                samples.push([GetPixel(dc,2,22),GetPixel(dc,12,50),GetPixel(dc,54,32)]);
                SelectObject(dc,old);
                let _=DeleteObject(image.into());
            }
        }
        unsafe { let _=DeleteDC(dc); DestroyWindow(owner)?; }
        for (index,palette) in [LIGHT,DARK].into_iter().enumerate() {
            assert_eq!(samples[index],[palette.bg,palette.pick,palette.bg]);
        }
        Ok(())
    }

    #[test]
    fn candidate_u20089_does_not_paint_a_blank_cell() -> Result<()> {
        let owner=owner()?;
        let mut value=example();
        value.candidates[0]='𠂉';
        let bmp=render(owner,&value,401,74,96,LIGHT,Options::INFO).expect("candidate bitmap");
        let mut visible_ink=0;
        unsafe {
            let dc=CreateCompatibleDC(None);
            let old=SelectObject(dc,bmp.into());
            for y in 40..61 { for x in 20..40 { if GetPixel(dc,x,y) != LIGHT.pick { visible_ink+=1; } } }
            SelectObject(dc,old);
            let _=DeleteObject(bmp.into()); let _=DeleteDC(dc); DestroyWindow(owner)?;
        }
        assert!(visible_ink>8,"candidate 𠂉 has no painted glyph or fallback label");
        Ok(())
    }

    #[test]
    fn compact_style_uses_less_height_and_large_type_increases_cell_size() {
        let compact=Options {info:false,size:22};
        let large=Options {info:false,size:32};
        assert!(compact.height()<Options::INFO.height());
        assert!(large.width(9)>compact.width(9) && large.height()>compact.height());
    }

    #[test]
    fn candidate_surface_has_smooth_transparent_outer_corners() -> Result<()> {
        let owner=owner()?;
        let opts=Options {info:false,size:22};
        let (w,h)=(opts.width(9),opts.height());
        let bmp=render(owner,&example(),w,h,96,LIGHT,opts).expect("a 32-bit candidate surface");
        let (corner,middle,feathered)=unsafe {
            let mut dib=DIBSECTION::default();
            let len=std::mem::size_of::<DIBSECTION>() as i32;
            assert_eq!(GetObjectW(bmp.into(),len,Some((&mut dib as *mut DIBSECTION).cast())),len);
            assert!(!dib.dsBm.bmBits.is_null());
            let bits=std::slice::from_raw_parts(dib.dsBm.bmBits.cast::<u32>(),(w*h) as usize);
            let feathered=(0..12).any(|y| (0..12).any(|x| (1..255).contains(&(bits[(y*w+x) as usize]>>24))));
            let values=(bits[0]>>24,bits[(w/2) as usize]>>24,feathered);
            let _=DeleteObject(bmp.into()); DestroyWindow(owner)?;
            values
        };
        assert_eq!((corner,middle,feathered),(0,255,true),"outer tray must have a transparent corner, an opaque rim, and antialiased pixels between");
        Ok(())
    }

    #[test]
    fn compact_strip_leaves_space_above_and_below_the_selection() -> Result<()> {
        let owner=owner()?;
        let options=Options {info:false,size:22};
        let (w,h)=(options.width(9),options.height());
        let bmp=render(owner,&example(),w,h,96,LIGHT,options).expect("bitmap");
        let samples=unsafe {
            let dc=CreateCompatibleDC(None);
            let old=SelectObject(dc,bmp.into());
            let values=[GetPixel(dc,24,1),GetPixel(dc,24,2),GetPixel(dc,24,h-3),GetPixel(dc,24,h-2),GetPixel(dc,1,h/2),GetPixel(dc,2,h/2)];
            SelectObject(dc,old);
            let _=DeleteObject(bmp.into()); let _=DeleteDC(dc); DestroyWindow(owner)?;
            values
        };
        assert!(h<=38,"22-point tray uses {h}px at 96 DPI");
        assert_eq!(samples,[LIGHT.bg,LIGHT.pick,LIGHT.pick,LIGHT.bg,LIGHT.bg,LIGHT.pick],"blue selection should have just a 2-DIP inset on the exterior edges");
        Ok(())
    }

    #[test]
    fn compact_blue_selection_extends_right_without_moving_its_left_edge() -> Result<()> {
        let owner=owner()?;
        let opts=Options {info:false,size:22};
        let mut bounds=Vec::new();
        for (dpi,expected_left,expected_right) in [(96,2,46),(144,3,69)] {
            let (w,h)=(opts.width(9)*dpi/96,opts.height()*dpi/96);
            let bmp=render(owner,&example(),w,h,dpi,DARK,opts).expect("rendered candidate strip");
            unsafe {
                let mut dib=DIBSECTION::default();
                let size=std::mem::size_of::<DIBSECTION>() as i32;
                assert_eq!(GetObjectW(bmp.into(),size,Some((&mut dib as *mut DIBSECTION).cast())),size);
                let bytes=std::slice::from_raw_parts(dib.dsBm.bmBits.cast::<u8>(),(w*h*4) as usize);
                let blue:Vec<_>=bytes.chunks_exact(4).enumerate().filter(|(_,b)| *b==[216,98,18,255]).map(|(i,_)|i as i32%w).collect();
                bounds.push((dpi,*blue.iter().min().unwrap(),*blue.iter().max().unwrap(),expected_left,expected_right));
                if dpi==144 && let Some(path)=std::env::var_os("HKSTROKE_RENDER_SAMPLE") {
                    let mut image=Vec::from(w.to_le_bytes());
                    image.extend(h.to_le_bytes()); image.extend(bytes);
                    std::fs::write(path,image).expect("save requested raw test fixture");
                }
                let _=DeleteObject(bmp.into());
            }
        }
        unsafe {DestroyWindow(owner)?;}
        for (dpi,left,right,expected_left,expected_right) in bounds {
            assert_eq!((left,right),(expected_left,expected_right),"blue bounds at {dpi} DPI");
        }
        Ok(())
    }

    #[test]
    fn right_paging_cues_mark_available_directions() -> Result<()> {
        let owner=owner()?;
        let opts=Options {info:false,size:22};
        let (w,h)=(opts.width(9),opts.height());
        let mut counts=Vec::new();
        for (page,pages) in [(1,3),(2,3),(3,3),(1,1)] {
            let mut value=example(); value.page=page; value.pages=pages;
            let bmp=render(owner,&value,w,h,96,LIGHT,opts).expect("candidate surface");
            unsafe {
                let dc=CreateCompatibleDC(None); let old=SelectObject(dc,bmp.into());
                let count=|ys:std::ops::Range<i32>| ys.flat_map(|y|(w-19..w-5).map(move |x|(x,y)))
                    .filter(|&(x,y)|GetPixel(dc,x,y)==LIGHT.muted).count();
                counts.push((count(6..h/2),count(h/2..h-6)));
                SelectObject(dc,old); let _=DeleteObject(bmp.into()); let _=DeleteDC(dc);
            }
        }
        unsafe {DestroyWindow(owner)?;}
        assert_eq!(counts.iter().map(|&(up,down)|(up>0,down>0)).collect::<Vec<_>>(),[(false,true),(true,true),(true,false),(false,false)]);
        Ok(())
    }

    #[test]
    fn paints_the_real_glyph_for_u20089_with_windows_cjk_fallback() -> Result<()> {
        let owner=owner()?;
        let dc=unsafe { GetDC(Some(owner)) };
        let base=font(22);
        let mut fonts=glyph::Fonts::new(base,22);
        let rendered=fonts.draw(dc,rect(1,1,100,100),'𠂉',LIGHT.ink);
        drop(fonts);
        unsafe {let _=DeleteObject(base.into()); ReleaseDC(Some(owner),dc); DestroyWindow(owner)?;}
        assert!(rendered,"U+20089 did not resolve to a real GDI glyph");
        Ok(())
    }

    #[test]
    fn rare_character_differs_from_an_unsupported_unicode_scalar() -> Result<()> {
        let owner=owner()?;
        let dc=unsafe { CreateCompatibleDC(None) };
        let mut drawings=Vec::new();
        for ch in ['𠂉','\u{10ffff}'] {
            let mut value=example(); value.candidates[0]=ch;
            let bitmap=render(owner,&value,401,74,96,LIGHT,Options::INFO).expect("candidate bitmap");
            let old=unsafe { SelectObject(dc,bitmap.into()) };
            let mut pixels=Vec::new();
            for y in 40..61 { for x in 20..40 { pixels.push(unsafe { GetPixel(dc,x,y) }); } }
            drawings.push(pixels);
            unsafe { SelectObject(dc,old); let _=DeleteObject(bitmap.into()); }
        }
        unsafe { let _=DeleteDC(dc); DestroyWindow(owner)?; }
        assert!(drawings[0]!=drawings[1],"a real glyph and unsupported candidate painted identically");
        Ok(())
    }
}