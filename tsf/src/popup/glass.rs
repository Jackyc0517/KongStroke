//! Optional compositor acrylic plate. No screen reads, captures or injection.
use std::ffi::c_void;
use windows::{Win32::{Foundation::{COLORREF, HWND, LPARAM, LRESULT, WPARAM}, Graphics::Gdi::*, System::LibraryLoader::{GetModuleHandleW,GetProcAddress}, UI::WindowsAndMessaging::*},core::{BOOL, w, s}};
use super::{Frame,TRAY_SUBCLASS};

#[repr(C)]
struct Accent { state:i32, flags:i32, color:u32, animation:i32 }
#[repr(C)]
struct Attribute { id:i32, data:*mut c_void, len:usize }
#[repr(C)]
struct Margins {left:i32,right:i32,top:i32,bottom:i32}

#[link(name="dwmapi",kind="raw-dylib")]
unsafe extern "system" {
    fn DwmSetWindowAttribute(hwnd:HWND,attr:u32,value:*const c_void,len:u32)->i32;
    fn DwmExtendFrameIntoClientArea(hwnd:HWND,margin:*const Margins)->i32;
}
type SetAccent=unsafe extern "system" fn(HWND,*mut Attribute)->BOOL;

unsafe extern "system" fn plate_proc(hwnd:HWND,msg:u32,wp:WPARAM,lp:LPARAM,id:usize,_:usize)->LRESULT {
    unsafe {match msg {
        WM_NCHITTEST=>LRESULT(HTTRANSPARENT as isize),
        WM_ERASEBKGND=>{
            let mut r=Default::default();
            if GetClientRect(hwnd,&mut r).is_ok(){FillRect(HDC(wp.0 as *mut c_void),&r,HBRUSH(GetStockObject(BLACK_BRUSH).0));}
            LRESULT(1)
        },
        WM_PAINT=>{
            let mut ps=PAINTSTRUCT::default();
            let dc=BeginPaint(hwnd,&mut ps);
            if !dc.is_invalid(){FillRect(dc,&ps.rcPaint,HBRUSH(GetStockObject(BLACK_BRUSH).0));}
            let _=EndPaint(hwnd,&ps);
            LRESULT(0)
        },
        WM_NCDESTROY=>{
            let _=super::RemoveWindowSubclass(hwnd,Some(plate_proc),id);
            super::DefSubclassProc(hwnd,msg,wp,lp)
        },
        _=>super::DefSubclassProc(hwnd,msg,wp,lp),
    }}
}

pub(super) struct Backdrop { hwnd:HWND, pub(super) tint:COLORREF }
impl Backdrop {
    pub(super) fn create(owner:HWND,tint:COLORREF)->Option<Self> {
        unsafe {
            // Feature detect the optional Windows compositor entry point, never load a third-party DLL.
            let user=GetModuleHandleW(w!("user32.dll")).ok()?;
            let func=GetProcAddress(user,s!("SetWindowCompositionAttribute"))?;
            let apply:SetAccent=std::mem::transmute(func);
            let hwnd=CreateWindowExW(WS_EX_TOOLWINDOW|WS_EX_NOACTIVATE|WS_EX_TRANSPARENT,w!("STATIC"),w!(""),WS_POPUP|WS_DISABLED,
                0,0,0,0,Some(owner),None,None,None).ok()?;
            let plate=Self {hwnd,tint};
            if !super::SetWindowSubclass(hwnd,Some(plate_proc),TRAY_SUBCLASS,0).as_bool(){return None;}
            let set=|attr,value:u32| DwmSetWindowAttribute(hwnd,attr,(&value as *const u32).cast(),4);
            let _=set(33,2); // ask DWM for round corners
            let _=set(34,0xffff_fffe); // no native line behind the custom outline
            // Ask for blur only. The acrylic preset applies a second veil that
            // hides the background on light themes. Direct2D owns the tint.
            let mut accent=Accent {state:3,flags:0,color:0,animation:0};
            let mut data=Attribute {id:19,data:(&mut accent as *mut Accent).cast(),len:std::mem::size_of::<Accent>()};
            let m=Margins {left:-1,right:-1,top:-1,bottom:-1};
            if !apply(hwnd,&mut data).as_bool() || DwmExtendFrameIntoClientArea(hwnd,&m)<0{return None;}
            Some(plate)
        }
    }
    pub(super) fn place(&self,tray:HWND,f:Frame,offset:i32) {
        unsafe {let _=SetWindowPos(self.hwnd,Some(tray),f.x,f.y+offset,f.width,f.height,SWP_NOACTIVATE|SWP_NOOWNERZORDER|SWP_SHOWWINDOW);}
    }
    pub(super) fn hide(&self){unsafe {let _=ShowWindow(self.hwnd,SW_HIDE);}}
}
impl Drop for Backdrop {fn drop(&mut self){unsafe{let _=DestroyWindow(self.hwnd);}}}
