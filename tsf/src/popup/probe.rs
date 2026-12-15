//! Manual material probe. The product never reads pixels; this test samples only
//! owned color patches, with foreground, bounds, and color-sentinel checks.
use super::*;

#[link(name="user32")]
unsafe extern "system" {
    fn SetThreadDpiAwarenessContext(ctx:isize)->isize;
    fn AttachThreadInput(from:u32,to:u32,attach:BOOL)->BOOL;
}
#[link(name="kernel32")]
unsafe extern "system" { fn GetCurrentThreadId()->u32; }
#[link(name="dwmapi",kind="raw-dylib")]
unsafe extern "system" { fn DwmFlush()->i32; }

const RED:COLORREF=rgb(220,20,60);
const BLUE:COLORREF=rgb(65,105,225);
unsafe extern "system" fn stage_proc(hwnd:HWND,msg:u32,wp:WPARAM,lp:LPARAM,id:usize,_:usize)->LRESULT {
    unsafe {match msg {
        WM_PAINT=>{
            let mut ps=PAINTSTRUCT::default();
            let dc=BeginPaint(hwnd,&mut ps);
            let (rb,bb)=(CreateSolidBrush(RED),CreateSolidBrush(BLUE));
            FillRect(dc,&rect(0,0,330,380),rb);
            FillRect(dc,&rect(330,0,700,380),bb);
            let _=DeleteObject(rb.into());let _=DeleteObject(bb.into());
            let _=EndPaint(hwnd,&ps);
            LRESULT(0)
        },
        WM_NCDESTROY=>{let _=RemoveWindowSubclass(hwnd,Some(stage_proc),id);DefSubclassProc(hwnd,msg,wp,lp)},
        _=>DefSubclassProc(hwnd,msg,wp,lp),
    }}
}
fn pump(ms:u64){
    let until=Instant::now()+std::time::Duration::from_millis(ms);
    while Instant::now()<until {
        unsafe {let mut m=MSG::default();while PeekMessageW(&mut m,None,0,0,PM_REMOVE).as_bool(){DispatchMessageW(&m);}}
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}
fn channels(color:COLORREF)->[i32;3] { [color.0 as i32&255,(color.0>>8) as i32&255,(color.0>>16) as i32&255] }
fn matches(a:COLORREF,b:COLORREF)->bool {channels(a).into_iter().zip(channels(b)).all(|(a,b)|(a-b).abs()<11)}

#[test]
#[ignore="Run on the interactive Windows desktop only; no installation or settings writes"]
fn live_candidate_glass_softens_owned_color_boundary() -> Result<()> {
    let previous=unsafe {SetThreadDpiAwarenessContext(-4)};
    assert_ne!(previous,0,"physical coordinate mode required");
    let result=(|| -> Result<()> {
        let wait_for_click=std::env::var_os("KONGSTROKE_GLASS_WAIT").is_some();
        let style=if wait_for_click {WS_OVERLAPPED|WS_CAPTION|WS_SYSMENU|WS_VISIBLE}else{WS_POPUP|WS_VISIBLE};
        let stage=unsafe {CreateWindowExW(WS_EX_TOPMOST,w!("STATIC"),w!("KongStroke material test — click here to measure"),style,
            160,140,700,380,None,None,None,None)?};
        let result=(|| -> Result<()> {
            assert!(unsafe {SetWindowSubclass(stage,Some(stage_proc),77,0)}.as_bool());
            let _=unsafe {SetForegroundWindow(stage)};
            unsafe {let _=InvalidateRect(Some(stage),None,true);}
            pump(260);
            unsafe {
                let foreground=GetForegroundWindow();
                if foreground!=stage && !foreground.0.is_null(){
                    let (here,there)=(GetCurrentThreadId(),GetWindowThreadProcessId(foreground,None));
                    let attached=there!=0 && there!=here && AttachThreadInput(here,there,true.into()).as_bool();
                    let _=SetForegroundWindow(stage);
                    if attached{let _=AttachThreadInput(here,there,false.into());}
                }
            }
            pump(150);
            if wait_for_click {
                println!("Click the title of the test window to start. No other windows are sampled.");
                let deadline=Instant::now()+std::time::Duration::from_secs(35);
                while Instant::now()<deadline && unsafe {GetForegroundWindow()}!=stage {pump(50);}
            }
            assert_eq!(unsafe {GetForegroundWindow()},stage,"fixture must own foreground; no samples taken");
            let mut origin=POINT::default();
            assert!(unsafe {ClientToScreen(stage,&mut origin)}.as_bool());
            let work=work_area(&rect(origin.x,origin.y,origin.x+700,origin.y+380)).unwrap();
            assert!(origin.x>=work.left && origin.x+650<=work.right && origin.y+310<=work.bottom,"fixture must stay on-screen");
            let popup=Popup::default();
            let mut p=Preview {strokes:String::new(),candidates:vec![' ';9],page:1,pages:1};
            p.candidates[0]='中';
            let anchor=rect(origin.x+128,origin.y+140,origin.x+129,origin.y+154);
            let pixel=|x,y| unsafe {let dc=GetDC(None);let color=GetPixel(dc,x,y);let _=ReleaseDC(None,dc);color};
            let check_stage=|| {
                assert_eq!(unsafe {GetForegroundWindow()},stage,"fixture lost foreground");
                assert!(matches(pixel(origin.x+240,origin.y+115),RED));
                assert!(matches(pixel(origin.x+420,origin.y+115),BLUE));
            };
            check_stage();
            popup.show_material(stage,anchor,&p,Animation::Off,None)?;
            let state={let slot=popup.handles.borrow();Rc::clone(&slot.as_ref().unwrap().paint)};
            let f=state.frame.get().unwrap();
            assert!(f.x<=origin.x+235 && f.x+f.width>origin.x+425 && f.y>=origin.y && f.y+f.height<origin.y+380);
            let row=f.y+7;
            let read=|| {
                check_stage();
                [240,324,330,336,420].map(|x|channels(pixel(origin.x+x,row)))
            };
            unsafe {DwmFlush();}pump(260);
            let solid=read();
            assert_eq!(solid[0],solid[4],"solid reference must hide both colors: {solid:?}");
            popup.close();
            let use_saved_appearance=std::env::var_os("KONGSTROKE_GLASS_SAVED").is_some();
            if use_saved_appearance {
                assert_eq!(user_dword(PREFERENCES,w!("Glass")),Some(1),"this test requires the already saved glass preference");
                popup.show(stage,anchor,&p)?;
            }else{popup.show_material(stage,anchor,&p,Animation::Off,Some(GlassMaterial::Soft))?;}
            unsafe {DwmFlush();}pump(620);
            let state={let slot=popup.handles.borrow();Rc::clone(&slot.as_ref().unwrap().paint)};
            assert_eq!(state.displayed.get(),Some((255,0)),"opening animation must settle");
            assert!(state.backdrop.borrow().is_some(),"compositor not available or transparency disabled");
            let glass=read();
            let sign=|c:[i32;3]|c[0]-c[2];
            let [l,sl,mid,sr,r]=glass.map(sign);
            println!("solid={solid:?} glass={glass:?} hue=[{l},{sl},{mid},{sr},{r}]");
            assert!(l-r>12 && l-sl>2 && sr-r>2 && (sl-sr).abs()<l-r,"no verified soft boundary");
            assert!(l-r>=60,"acrylic tint masks too much of the underlying color: {glass:?}");
            let measure=|n| -> Result<i32> {
                popup.show_material(stage,anchor,&p,Animation::Off,Some(n))?;
                unsafe {DwmFlush();}pump(180);
                let levels=read().map(sign);
                Ok(levels[0]-levels[4])
            };
            let soft=measure(GlassMaterial::Soft)?;
            let clear=measure(GlassMaterial::Clear)?;
            assert_eq!(unsafe {GetForegroundWindow()},stage,"candidate must not steal focus");
            println!("background transfer: soft={soft}, clear={clear}");
            assert!(clear-soft>=15,"Clear must visibly transmit more background than Soft");
            popup.close();
            assert!(state.frame.get().is_none() && state.backdrop.borrow().is_none(),"backdrop must be cleaned up");
            Ok(())
        })();
        unsafe {DestroyWindow(stage)?;}
        result
    })();
    unsafe {SetThreadDpiAwarenessContext(previous);}
    result
}
