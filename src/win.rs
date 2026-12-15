use hk_stroke_preview::{candidates, key_to_stroke, stroke_glyph};
use std::cell::RefCell;
use std::ptr::null;

const TITLE: &str = "香港筆劃 · UIOJKL 預覽";
const WM_DESTROY: u32 = 0x0002;
const WM_SETFONT: u32 = 0x0030;
const WM_KEYDOWN: u32 = 0x0100;
const WM_CHAR: u32 = 0x0102;
const PAGE: usize = 9;
const LIMIT: usize = PAGE * 20;

type Hwnd = isize;

#[repr(C)]
struct WindowClass {
    style: u32,
    proc: Option<unsafe extern "system" fn(Hwnd, u32, usize, isize) -> isize>,
    cls_extra: i32,
    wnd_extra: i32,
    instance: isize,
    icon: isize,
    cursor: isize,
    background: isize,
    menu: *const u16,
    name: *const u16,
}

#[repr(C)]
struct Message {
    hwnd: Hwnd,
    message: u32,
    wparam: usize,
    lparam: isize,
    time: u32,
    x: i32,
    y: i32,
    private: u32,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleW(name: *const u16) -> isize;
    fn GetLastError() -> u32;
}

#[link(name = "user32")]
unsafe extern "system" {
    fn RegisterClassW(class: *const WindowClass) -> u16;
    fn CreateWindowExW(ex: u32, class: *const u16, title: *const u16, style: u32,
                       x: i32, y: i32, width: i32, height: i32,
                       parent: Hwnd, menu: isize, instance: isize, param: isize) -> Hwnd;
    fn DefWindowProcW(hwnd: Hwnd, msg: u32, wp: usize, lp: isize) -> isize;
    fn DestroyWindow(hwnd: Hwnd) -> i32;
    fn ShowWindow(hwnd: Hwnd, show: i32) -> i32;
    fn UpdateWindow(hwnd: Hwnd) -> i32;
    fn SetFocus(hwnd: Hwnd) -> Hwnd;
    fn LoadCursorW(instance: isize, name: *const u16) -> isize;
    fn PostQuitMessage(exit: i32);
    fn SetWindowTextW(hwnd: Hwnd, text: *const u16) -> i32;
    fn GetWindowTextW(hwnd: Hwnd, buffer: *mut u16, count: i32) -> i32;
    fn SendMessageW(hwnd: Hwnd, msg: u32, wp: usize, lp: isize) -> isize;
    fn GetMessageW(msg: *mut Message, hwnd: Hwnd, min: u32, max: u32) -> i32;
    fn TranslateMessage(msg: *const Message) -> i32;
    fn DispatchMessageW(msg: *const Message) -> isize;
    fn MessageBoxW(hwnd: Hwnd, message: *const u16, caption: *const u16, flags: u32) -> i32;
}

#[link(name = "gdi32")]
unsafe extern "system" {
    fn CreateFontW(height: i32, width: i32, esc: i32, orientation: i32, weight: i32,
                   italic: u32, underline: u32, strike: u32, charset: u32, precision: u32,
                   clip: u32, quality: u32, family: u32, face: *const u16) -> isize;
}

struct Panel {
    pattern: String,
    results: Vec<char>,
    page: usize,
    entered: String,
    pending: Hwnd,
    choices: Hwnd,
    output: Hwnd,
}

thread_local! {
    static PANEL: RefCell<Option<Panel>> = const { RefCell::new(None) };
}

fn wide(text: &str) -> Vec<u16> { text.encode_utf16().chain(Some(0)).collect() }

fn set_text(hwnd: Hwnd, text: &str) {
    unsafe { SetWindowTextW(hwnd, wide(text).as_ptr()); }
}

fn get_text(hwnd: Hwnd) -> String {
    let mut buffer = [0u16; 1024];
    let count = unsafe { GetWindowTextW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32) };
    String::from_utf16_lossy(&buffer[..count as usize])
}

impl Panel {
    fn refresh_lookup(&mut self) {
        self.results = candidates(&self.pattern, LIMIT);
        self.page = 0;
    }

    fn commit(&mut self, index: usize) {
        if let Some(&ch) = self.results.get(self.page * PAGE + index) {
            self.entered.push(ch);
            if self.entered.chars().count() > 64 {
                self.entered.remove(0);
            }
            self.pattern.clear();
            self.refresh_lookup();
        }
    }

    fn on_char(&mut self, key: char) {
        match key {
            '\u{8}' if !self.pattern.is_empty() => { self.pattern.pop(); self.refresh_lookup(); }
            '\u{8}' => { self.entered.pop(); }
            '\u{1b}' => { self.pattern.clear(); self.refresh_lookup(); }
            ' ' => self.commit(0),
            '1'..='9' => self.commit((key as u8 - b'1') as usize),
            key => {
                if let Some(stroke) = key_to_stroke(key).filter(|_| self.pattern.len() < 64) {
                    self.pattern.push(stroke);
                    self.refresh_lookup();
                }
            }
        }
        self.render();
    }

    fn render(&self) {
        let shown: String = self.pattern.chars().map(stroke_glyph).collect();
        set_text(self.pending, &if shown.is_empty() { "筆劃：—".into() } else { format!("筆劃：{shown}") });
        let candidates = if self.pattern.is_empty() {
            "按筆劃鍵開始".into()
        } else if self.results.is_empty() {
            "冇符合嘅候選".into()
        } else {
            self.results.iter().skip(self.page * PAGE).take(PAGE).enumerate()
                .map(|(i, ch)| format!("{} {ch}", i + 1)).collect::<Vec<_>>().join("  ")
        };
        set_text(self.choices, &candidates);
        set_text(self.output, &self.entered);
    }
}

unsafe extern "system" fn proc(hwnd: Hwnd, msg: u32, wp: usize, lp: isize) -> isize {
    match msg {
        WM_DESTROY => { unsafe { PostQuitMessage(0); } 0 }
        WM_CHAR => {
            if let Some(key) = char::from_u32(wp as u32) {
                PANEL.with_borrow_mut(|panel| {
                    if let Some(panel) = panel { panel.on_char(key); }
                });
            }
            0
        }
        WM_KEYDOWN if matches!(wp, 0x21 | 0x22) => {
            PANEL.with_borrow_mut(|panel| {
                if let Some(panel) = panel {
                    if wp == 0x21 { panel.page = panel.page.saturating_sub(1); }
                    else if (panel.page + 1) * PAGE < panel.results.len() { panel.page += 1; }
                    panel.render();
                }
            });
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

fn last_error(context: &str) -> String {
    format!("{context}: Win32 error {}", unsafe { GetLastError() })
}

fn label(parent: Hwnd, instance: isize, text: &str, y: i32, height: i32, size: i32) -> Result<Hwnd, String> {
    let hwnd = unsafe {
        CreateWindowExW(0, wide("STATIC").as_ptr(), wide(text).as_ptr(), 0x5000_0000,
                       22, y, 580, height, parent, 0, instance, 0)
    };
    if hwnd == 0 { return Err(last_error("CreateWindowExW STATIC")); }
    let font = unsafe { CreateFontW(-size, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0,
                                     wide("Microsoft JhengHei UI").as_ptr()) };
    if font != 0 { unsafe { SendMessageW(hwnd, WM_SETFONT, font as usize, 0); } }
    Ok(hwnd)
}

fn create_window() -> Result<Hwnd, String> {
    let instance = unsafe { GetModuleHandleW(null()) };
    let class_name = wide("KongStrokePreview_0_1");
    let class = WindowClass {
        style: 0, proc: Some(proc), cls_extra: 0, wnd_extra: 0, instance,
        icon: 0, cursor: unsafe { LoadCursorW(0, 32512usize as *const u16) },
        background: 6, menu: null(), name: class_name.as_ptr(),
    };
    if unsafe { RegisterClassW(&class) } == 0 { return Err(last_error("RegisterClassW")); }
    let hwnd = unsafe {
        CreateWindowExW(0, class_name.as_ptr(), wide(TITLE).as_ptr(), 0x00ca_0000,
                       i32::MIN, i32::MIN, 642, 402, 0, 0, instance, 0)
    };
    if hwnd == 0 { return Err(last_error("CreateWindowExW preview")); }
    label(hwnd, instance, "廣東話全碼筆劃", 16, 34, 26)?;
    label(hwnd, instance, "U 橫　I 豎　O 撇　J 點　K 折　L 萬用", 56, 30, 19)?;
    label(hwnd, instance, "空格／1–9 選字・PgUp/PgDn 翻頁・Backspace 刪筆・Esc 清碼", 94, 26, 15)?;
    let pending = label(hwnd, instance, "", 133, 38, 21)?;
    let choices = label(hwnd, instance, "", 174, 70, 22)?;
    label(hwnd, instance, "已輸入（只喺呢個視窗示範）", 249, 30, 16)?;
    let output = label(hwnd, instance, "", 279, 75, 25)?;
    let panel = Panel { pattern: String::new(), results: Vec::new(), page: 0, entered: String::new(), pending, choices, output };
    panel.render();
    PANEL.with_borrow_mut(|slot| *slot = Some(panel));
    Ok(hwnd)
}

pub fn run() {
    let hwnd = match create_window() {
        Ok(hwnd) => hwnd,
        Err(error) => {
            unsafe { MessageBoxW(0, wide(&error).as_ptr(), wide(TITLE).as_ptr(), 0x10); }
            std::process::exit(1);
        }
    };
    unsafe {
        ShowWindow(hwnd, 1);
        UpdateWindow(hwnd);
        SetFocus(hwnd);
        let mut message: Message = std::mem::zeroed();
        while GetMessageW(&mut message, 0, 0, 0) > 0 {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

fn send(hwnd: Hwnd, text: &str) {
    for ch in text.chars() { unsafe { SendMessageW(hwnd, WM_CHAR, ch as usize, 0); } }
}

pub fn check_window() -> Result<String, String> {
    let hwnd = create_window()?;
    let result = (|| {
        let (pending, choices, output) = PANEL.with_borrow(|panel| {
            let panel = panel.as_ref().expect("created preview state");
            (panel.pending, panel.choices, panel.output)
        });
        send(hwnd, "IKUI");
        if !get_text(pending).ends_with("丨乛一丨") || !get_text(choices).contains('中') {
            return Err(format!("FAIL exact preview: {} / {}", get_text(pending), get_text(choices)));
        }
        send(hwnd, "\u{8}I ");
        if get_text(output) != "中" { return Err(format!("FAIL commit: {}", get_text(output))); }
        send(hwnd, "IKLI");
        if !get_text(pending).ends_with("丨乛*丨") || !get_text(choices).contains('中') {
            return Err(format!("FAIL wildcard preview: {} / {}", get_text(pending), get_text(choices)));
        }
        send(hwnd, "\u{1b}UOIK1");
        if get_text(output) != "中冇" || get_text(pending) != "筆劃：—" {
            return Err(format!("FAIL clear / numeric selection: {}", get_text(output)));
        }
        Ok("PASS: Win32 window; UIOJKL; exact and wildcard candidates; Backspace; Space; Escape; numeric selection. Read-back: 中冇\n".into())
    })();
    unsafe { DestroyWindow(hwnd); }
    result
}