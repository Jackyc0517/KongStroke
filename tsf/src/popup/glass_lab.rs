//! Standalone comparison fixture, never compiled into the installed DLL.
use super::*;
use std::{io::Write, path::Path, ptr::null_mut};
use windows::{Win32::Foundation::E_FAIL, core::HSTRING};

#[link(name="user32")]
unsafe extern "system" { fn SetThreadDpiAwarenessContext(ctx:isize)->isize; }
#[link(name="dwmapi",kind="raw-dylib")]
unsafe extern "system" { fn DwmFlush()->i32; }

const W:i32=740;
const H:i32=520;
const INSET:i32=12;
const SHOT_W:i32=W-2*INSET;
const SHOT_H:i32=H-2*INSET;
const TRAY_X:i32=207;
const TRAY_W:i32=337;
const TRAY_H:i32=38;
const ROWS:[i32;3]=[147,275,403];
const MIDDLE:i32=362;
const L:COLORREF=rgb(214,143,156);
const R:COLORREF=rgb(116,155,224);
const NAMES:[&str;3]=["A  ｜  10.5.3 · 最大透明程度", "B  ｜  柔霧 · 淡底色、幼高光", "C  ｜  通透 · 更少底色、幼高光"];
thread_local! {
    static SCENE:Cell<usize>=const {Cell::new(2)};
    static NIGHT:Cell<bool>=const {Cell::new(false)};
    static SHIFT:Cell<i32>=const {Cell::new(0)};
}

unsafe fn fill(dc:HDC, area:RECT, color:COLORREF) {
    unsafe {let brush=CreateSolidBrush(color); FillRect(dc,&area,brush); let _=DeleteObject(brush.into());}
}
fn label(dc:HDC,x:i32,y:i32,s:&str) {
    let wide:Vec<_>=s.encode_utf16().collect();
    unsafe {let _=TextOutW(dc,x,y,&wide);}
}
unsafe extern "system" fn stage_paint(hwnd:HWND,msg:u32,wp:WPARAM,lp:LPARAM,id:usize,_:usize)->LRESULT {
    unsafe {match msg {
        WM_NCHITTEST=>DefWindowProcW(hwnd,msg,wp,lp),
        WM_PAINT=>{
            let mut ps=PAINTSTRUCT::default(); let dc=BeginPaint(hwnd,&mut ps);
            let dark=NIGHT.get(); let scene=SCENE.get();
            let bg=if dark {rgb(26,29,36)}else{rgb(247,248,251)};
            let fg=if dark {rgb(234,237,245)}else{rgb(24,31,48)};
            let paper=if dark {rgb(40,43,52)}else{rgb(255,255,255)};
            let face=super::named_font("Microsoft JhengHei UI",-18);
            let old=SelectObject(dc,face.into());
            fill(dc,rect(0,0,W,H),bg);
            SetTextColor(dc,fg); SetBkMode(dc,TRANSPARENT);
            label(dc,32,19,"港筆  /  原生毛玻璃對照");
            label(dc,32,51,"1 白底　2 密集文字　3 彩色背景　T 明暗　M 移動背景　Esc 關閉");
            for (i,y) in ROWS.into_iter().enumerate() {
                label(dc,32,y-60,NAMES[i]);
                fill(dc,rect(32,y-33,W-32,y+68),paper);
                match scene {
                    0=>{},
                    1=>{for k in 0..4 { label(dc,62+SHIFT.get(),y-24+k*22,"背景測試文字 001　港島中環　背景測試文字 002　九龍油麻地"); }},
                    _=>{
                        // The repeated red/blue boundary is exactly the same underneath each tray.
                        let split=MIDDLE+SHIFT.get();
                        fill(dc,rect(32,y-33,split,y+68),L);
                        fill(dc,rect(split,y-33,W-32,y+68),R);
                        for k in 0..12 {
                            let x=410+k*20;
                            fill(dc,rect(x,y-33,(x+6).min(W-32),y+2),rgb(166,189,234));
                        }
                        fill(dc,rect(32,y+55,W-32,y+68),rgb(198,215,240));
                    }
                }
            }
            label(dc,32,489,match scene {0=>"背景：記事本白底（深色模式切換為實色深底）",1=>"背景：密集文字（測試輸入法與底下文字是否打架）",_=>"背景：合成彩色場景（觀察色界有冇柔化）"});
            SelectObject(dc,old);let _=DeleteObject(face.into());let _=EndPaint(hwnd,&ps);LRESULT(0)
        }
        WM_NCDESTROY=>{let _=RemoveWindowSubclass(hwnd,Some(stage_paint),id);DefSubclassProc(hwnd,msg,wp,lp)}
        _=>DefSubclassProc(hwnd,msg,wp,lp),
    }}
}

struct Stage(HWND);
impl Drop for Stage {fn drop(&mut self){ unsafe {if IsWindow(Some(self.0)).as_bool(){let _=DestroyWindow(self.0);}} }}
struct Tray { hwnd:HWND, plate:glass::Backdrop, bmp:HBITMAP }
impl Drop for Tray { fn drop(&mut self) {unsafe{let _=DestroyWindow(self.hwnd);let _=DeleteObject(self.bmp.into());}} }
fn origin(stage:HWND)->Result<POINT>{let mut o=POINT::default();if unsafe {ClientToScreen(stage,&mut o)}.as_bool(){Ok(o)}else{Err(E_FAIL.into())}}
fn trays(stage:HWND,renderer:&surface::Renderer,p:Palette)->Result<Vec<Tray>> {
    let o=origin(stage)?;
    let value=Preview {strokes:String::new(),candidates:"中嘢畀喎啱囉同".chars().collect(),page:1,pages:2};
    ROWS.into_iter().enumerate().map(|(i,y)|unsafe {
        let x=o.x+TRAY_X;let y=o.y+y;
        let plate=glass::Backdrop::create(stage,p.bg).ok_or(E_FAIL)?;
        let bmp=renderer.render_lab(&value,TRAY_W,TRAY_H,96,p,i)?;
        let hwnd=match CreateWindowExW(WS_EX_TOOLWINDOW|WS_EX_NOACTIVATE|WS_EX_LAYERED|WS_EX_TRANSPARENT,w!("STATIC"),w!(""),
            WS_POPUP|WS_DISABLED,x,y,TRAY_W,TRAY_H,Some(stage),None,None,None) {
            Ok(h)=>h,Err(e)=>{let _=DeleteObject(bmp.into());return Err(e);}
        };
        let tray=Tray {hwnd,plate,bmp};
        let f=Frame {bitmap:tray.bmp,x,y,width:TRAY_W,height:TRAY_H};
        f.paint(hwnd,255,0)?;
        SetWindowPos(hwnd,Some(HWND_TOP),0,0,0,0,SWP_NOMOVE|SWP_NOSIZE|SWP_NOACTIVATE|SWP_SHOWWINDOW|SWP_NOOWNERZORDER)?;
        tray.plate.place(hwnd,f,0);
        Ok(tray)
    }).collect()
}
fn flush(ms:u64){
    let end=Instant::now()+std::time::Duration::from_millis(ms);
    while Instant::now()<end {unsafe {let mut m=MSG::default();while PeekMessageW(&mut m,None,0,0,PM_REMOVE).as_bool(){let _=TranslateMessage(&m);DispatchMessageW(&m);}}std::thread::sleep(std::time::Duration::from_millis(12));}
    unsafe {DwmFlush();}
}
fn track_scene_shift(stage:HWND)->Result<()> {
    let o=origin(stage)?;
    let sample=|| -> Result<i32> {unsafe {
        if GetForegroundWindow()!=stage {return Err(E_FAIL.into());}
        let dc=GetDC(None);
        let sentinels=(GetPixel(dc,o.x+56,o.y+ROWS[2]+22),GetPixel(dc,o.x+678,o.y+ROWS[2]+22));
        let c=GetPixel(dc,o.x+MIDDLE+20,o.y+ROWS[2]+7);
        let _=ReleaseDC(None,dc);
        if sentinels!=(L,R) {return Err(E_FAIL.into());}
        Ok((c.0&255) as i32-((c.0>>16)&255) as i32)
    }};
    let before=sample()?;
    SHIFT.set(46);
    unsafe {let _=InvalidateRect(Some(stage),None,true);}
    flush(350);
    let after=sample();
    SHIFT.set(0);
    unsafe {let _=InvalidateRect(Some(stage),None,true);}
    flush(200);
    let after=after?;
    println!("native live movement with fixed tray: {before} -> {after}");
    assert!(after-before>=45,"changing the backdrop must change the pixels without redrawing the tray");
    Ok(())
}

fn measure_and_capture(stage:HWND,path:&Path,scene:usize)->std::result::Result<(),Box<dyn std::error::Error>>{
    let o=origin(stage)?;
    unsafe {
        if GetForegroundWindow()!=stage {return Err("fixture not foreground; no capture".into());}
        let screen=GetDC(None);
        let check=(||->std::result::Result<(),Box<dyn std::error::Error>> {
            let p=|x,y|GetPixel(screen,o.x+x,o.y+y);
            if scene==2 {
                for y in ROWS {if p(56,y+22)!=L || p(678,y+22)!=R {return Err("synthetic scene sentinels do not match; no capture".into());}}
                let diff=|a:COLORREF| (a.0&255) as i32-((a.0>>16)&255) as i32;
                let measured=ROWS.map(|y| {
                    let d=[MIDDLE-72,MIDDLE-7,MIDDLE,MIDDLE+7,MIDDLE+115].map(|x|diff(p(x,y+7)));
                    (d[0]-d[4],d)
                });
                println!("native color transfer (A/B/C): {measured:?}");
                assert!(measured[0].0<measured[1].0 && measured[1].0<measured[2].0,"composited colors must get clearer");
                assert!(measured.iter().all(|(_,v)|v[0]>v[1] && v[1]>v[3] && v[3]>v[4]),"color edge must be softened in all modes");
            }
            let mut bounds=RECT::default();GetClientRect(stage,&mut bounds)?;
            let work=work_area(&rect(o.x,o.y,o.x+W,o.y+H)).ok_or("no monitor")?;
            if bounds.right<W || bounds.bottom<H || o.x<work.left || o.y<work.top || o.x+W>work.right || o.y+H>work.bottom {return Err("stage is not fully on-screen; no capture".into());}
            for y in (INSET..H-INSET).step_by(11){for x in (INSET..W-INSET).step_by(11){
                let h=WindowFromPoint(POINT{x:o.x+x,y:o.y+y});
                if GetAncestor(h,GA_ROOTOWNER)!=stage && h!=stage {return Err(format!("point {x},{y} is outside the visible fixture; no capture").into());}
            }}
            if GetForegroundWindow()!=stage {return Err("foreground changed; no capture".into());}
            save_bitmap(screen,o,path)
        })();
        let _=ReleaseDC(None,screen);
        check
    }
}
unsafe fn save_bitmap(screen:HDC,o:POINT,path:&Path)->std::result::Result<(),Box<dyn std::error::Error>> {
    unsafe {
        let info=BITMAPINFO {bmiHeader:BITMAPINFOHEADER{biSize:40,biWidth:SHOT_W,biHeight:-SHOT_H,biPlanes:1,biBitCount:32,biCompression:BI_RGB.0,..Default::default()},..Default::default()};
        let mut bits=null_mut();
        let image=CreateDIBSection(Some(screen),&info,DIB_RGB_COLORS,&mut bits,None,0)?;
        let dc=CreateCompatibleDC(Some(screen));
        if dc.is_invalid(){let _=DeleteObject(image.into());return Err("no compatible DC".into());}
        let prev=SelectObject(dc,image.into());
        let result=(|| -> std::result::Result<(),Box<dyn std::error::Error>> {
            if prev.is_invalid() || bits.is_null(){return Err("no bitmap storage".into());}
            BitBlt(dc,0,0,SHOT_W,SHOT_H,Some(screen),o.x+INSET,o.y+INSET,SRCCOPY|CAPTUREBLT)?;
            let _=GdiFlush();
            let size=(SHOT_W*SHOT_H*4) as u32;
            let mut out=std::fs::OpenOptions::new().write(true).create_new(true).open(path)?;
            let mut header=vec![b'B',b'M'];
            for n in [54+size,0,54,40,SHOT_W as u32,(-SHOT_H) as u32,0x00200001,0,size,0,0,0,0] {header.extend(n.to_le_bytes());}
            out.write_all(&header)?;
            out.write_all(std::slice::from_raw_parts(bits.cast::<u8>(),size as usize))?;
            Ok(())
        })();
        if !prev.is_invalid(){SelectObject(dc,prev);}
        let _=DeleteDC(dc);let _=DeleteObject(image.into());
        result
    }
}

#[test]
#[ignore="Interactive standalone glass comparison. No installation; click the test window if needed."]
fn compare_live_glass_materials()->std::result::Result<(),Box<dyn std::error::Error>> {
    let evidence=std::env::var_os("KONGSTROKE_GLASS_LAB_EVIDENCE");
    if appearance().1 || user_dword(PERSONALIZE,w!("EnableTransparency"))!=Some(1)
        || unsafe {GetSystemMetrics(SM_REMOTESESSION)}!=0 {return Err("requires local desktop with transparency enabled and high contrast off".into());}
    let previous=unsafe{SetThreadDpiAwarenessContext(-4)};
    let result=(||{
        if previous==0 {return Err("requires physical coordinate mode".into());}
        let renderer=surface::Renderer::new()?;
        let title=HSTRING::from("KongStroke Glass Lab — 港筆玻璃對照");
        let mut outer=rect(0,0,W,H);
        unsafe {AdjustWindowRectEx(&mut outer,WS_CAPTION|WS_SYSMENU,false,WS_EX_TOPMOST)?;}
        let hwnd=unsafe{CreateWindowExW(WS_EX_TOPMOST,w!("STATIC"),&title,WS_CAPTION|WS_SYSMENU|WS_VISIBLE,
            100,85,outer.right-outer.left,outer.bottom-outer.top,None,None,None,None)?};
        let stage=Stage(hwnd);
        unsafe {if !SetWindowSubclass(stage.0,Some(stage_paint),83,0).as_bool(){return Err("stage subclass failed".into());}
            let _=SetForegroundWindow(stage.0);let _=InvalidateRect(Some(stage.0),None,true);}
        let mut owned=trays(hwnd,&renderer,LIGHT)?;
        if let Some(dir)=evidence {
            let t=Instant::now()+std::time::Duration::from_secs(30);
            println!("Click the test window if it is not active.");
            while unsafe{GetForegroundWindow()}!=hwnd && Instant::now()<t {flush(40);}
            for (scene,dark,file) in [(2,false,"03-color.bmp"),(1,false,"02-dense.bmp"),(0,false,"01-white.bmp"),(2,true,"04-dark.bmp")] {
                SCENE.set(scene);NIGHT.set(dark);
                unsafe {let _=InvalidateRect(Some(hwnd),None,true);}
                if dark {owned.clear();owned=trays(hwnd,&renderer,DARK)?;}
                flush(500);
                measure_and_capture(hwnd,&Path::new(&dir).join(file),scene)?;
                if scene==2 && !dark {track_scene_shift(hwnd)?;}
            }
        } else {
            let mut last=origin(hwnd)?;
            let mut msg=MSG::default();
            while unsafe {IsWindow(Some(hwnd))}.as_bool() && unsafe{GetMessageW(&mut msg,None,0,0)}.0>0 {
                let d=if msg.hwnd==hwnd && msg.message==WM_KEYDOWN {match msg.wParam.0 {
                    0x31..=0x33=>{SCENE.set(msg.wParam.0-0x31);true},
                    0x54=>{NIGHT.set(!NIGHT.get());true},
                    0x4d=>{SHIFT.set(if SHIFT.get()==0{46}else{0});unsafe {let _=InvalidateRect(Some(hwnd),None,true);};false},
                    0x1b=>break,
                    _=>false,
                }}else{false};
                unsafe {let _=TranslateMessage(&msg);DispatchMessageW(&msg);}
                if !unsafe{IsWindow(Some(hwnd))}.as_bool(){break;}
                let o=origin(hwnd)?;
                if d || o!=last {
                    last=o;
                    unsafe {let _=InvalidateRect(Some(hwnd),None,true);}
                    owned.clear();owned=trays(hwnd,&renderer,if NIGHT.get(){DARK}else{LIGHT})?;
                }
            }
        }
        drop(owned);
        Ok(())
    })();
    if previous!=0 {unsafe{SetThreadDpiAwarenessContext(previous);}}
    result
}
