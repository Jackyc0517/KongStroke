//! The Windows language-bar input-mode button; no hooks or tray process.
use crate::{ModuleLease, service::{Input,ModeOrigin}};
use std::{cell::{Cell,RefCell},rc::{Rc,Weak}};
use windows::{Win32::{Foundation::{E_INVALIDARG,E_NOINTERFACE,E_NOTIMPL,E_POINTER,POINT,RECT},UI::{TextServices::*,WindowsAndMessaging::{CreateIconFromResourceEx,GetSystemMetrics,HICON,IMAGE_FLAGS,SM_CXSMICON}}},core::{BOOL,BSTR,GUID,IUnknown,Interface,Ref,Result,implement}};

const CHINESE_ICON: &[u8]=include_bytes!("../assets/mode-glyphs/Chinese.ico");
const ENGLISH_ICON: &[u8]=include_bytes!("../assets/mode-glyphs/English.ico");

fn icon_for_mode(english:bool)->Result<HICON>{
    let ico=if english {ENGLISH_ICON}else{CHINESE_ICON};
    let size=unsafe {GetSystemMetrics(SM_CXSMICON)}.clamp(16,48);
    let count=u16::from_le_bytes([ico[4],ico[5]]) as usize;
    // Pick the smallest frame that needn't be upscaled, with the largest as fallback.
    let entry=ico[6..6+count*16].chunks_exact(16).min_by_key(|e|{
        let width=i32::from(e[0]);
        (width<size,width.abs_diff(size))
    }).ok_or(E_INVALIDARG)?;
    let len=u32::from_le_bytes(entry[8..12].try_into().unwrap()) as usize;
    let start=u32::from_le_bytes(entry[12..16].try_into().unwrap()) as usize;
    let image=ico.get(start..start.checked_add(len).ok_or(E_INVALIDARG)?).ok_or(E_INVALIDARG)?;
    // The packaged ICO contains DIB frames. Windows requires DWORD-aligned bits and
    // the caller owns the returned HICON, so never share a handle between requests.
    let mut aligned=vec![0u32;image.len().div_ceil(4)];
    let bytes=unsafe{std::slice::from_raw_parts_mut(aligned.as_mut_ptr().cast(),image.len())};
    bytes.copy_from_slice(image);
    unsafe {CreateIconFromResourceEx(bytes,true,0x0003_0000,size,size,IMAGE_FLAGS(0))}
}

#[derive(Default)]
pub(crate) struct Updates {
    sink: RefCell<Option<ITfLangBarItemSink>>,
}
impl Updates {
    pub fn mode_changed(&self) {
        let sink=self.sink.borrow().clone();
        if let Some(sink)=sink {unsafe{let _=sink.OnUpdate(TF_LBI_ICON|TF_LBI_TEXT|TF_LBI_TOOLTIP);}}
    }
    pub fn disconnect(&self){drop(self.sink.take());}
}

struct ClickContext { manager: ITfThreadMgr, tid: u32, active: Cell<bool> }
pub(crate) struct Registration {manager:ITfLangBarItemMgr,item:ITfLangBarItem,context:Rc<ClickContext>}
impl Registration {
    pub fn add(thread:&ITfThreadMgr,tid:u32,input:&Rc<Input>)->Result<Self>{
        let manager=thread.cast::<ITfLangBarItemMgr>()?;
        let context=Rc::new(ClickContext {manager:thread.clone(),tid,active:Cell::new(true)});
        let item=button(input,Rc::downgrade(&context)).cast::<ITfLangBarItem>()?;
        unsafe{manager.AddItem(&item)?;}
        Ok(Self {manager,item,context})
    }
}
impl Drop for Registration {fn drop(&mut self){self.context.active.set(false);unsafe{let _=self.manager.RemoveItem(&self.item);}}}
fn button(input:&Rc<Input>,context:Weak<ClickContext>)->ITfLangBarItemButton {
    Button {_lease:ModuleLease::new(),input:Rc::downgrade(input),context,hidden:Cell::default()}.into()
}

#[cfg(test)]
pub(crate) fn click_for_test(manager:&ITfThreadMgr,tid:u32,input:&Rc<Input>)->Result<()> {
    let context=Rc::new(ClickContext {manager:manager.clone(),tid,active:Cell::new(true)});
    let item=button(input,Rc::downgrade(&context));
    unsafe {item.OnClick(TF_LBI_CLK_LEFT,POINT::default(),std::ptr::null())}
}

#[implement(ITfLangBarItemButton,ITfSource)]
struct Button {_lease:ModuleLease,input:Weak<Input>,context:Weak<ClickContext>,hidden:Cell<bool>}
impl Button_Impl {
    fn english(&self)->bool {self.input.upgrade().is_some_and(|i|i.english())}
}
impl ITfLangBarItem_Impl for Button_Impl {
    fn GetInfo(&self,info:*mut TF_LANGBARITEMINFO)->Result<()> {
        if info.is_null(){return Err(E_POINTER.into());}
        let mut value=TF_LANGBARITEMINFO{clsidService:crate::CLSID_HK_STROKE,guidItem:GUID_LBI_INPUTMODE,
            dwStyle:TF_LBI_STYLE_BTN_BUTTON|TF_LBI_STYLE_SHOWNINTRAY, ..Default::default()};
        for (dst,src) in value.szDescription.iter_mut().zip("港筆中英文切換".encode_utf16()){*dst=src;}
        unsafe{info.write(value);}
        Ok(())
    }
    fn GetStatus(&self)->Result<u32>{Ok(if self.hidden.get(){TF_LBI_STATUS_HIDDEN}else{0})}
    fn Show(&self,show:BOOL)->Result<()>{self.hidden.set(!show.as_bool());Ok(())}
    fn GetTooltipString(&self)->Result<BSTR>{Ok(BSTR::from(if self.english(){"港筆：英文模式（按一下切換）"}else{"港筆：中文模式（按一下切換）"}))}
}
impl ITfLangBarItemButton_Impl for Button_Impl {
    fn OnClick(&self,click:TfLBIClick,_:&POINT,_:*const RECT)->Result<()> {
        if click==TF_LBI_CLK_LEFT && let Some(input)=self.input.upgrade()
            && let Some(context)=self.context.upgrade().filter(|c|c.active.get()) {
            input.switch_mode(Some(ModeOrigin{manager:&context.manager,tid:context.tid,expected_context:None}));
        }
        Ok(())
    }
    fn InitMenu(&self,_:Ref<ITfMenu>)->Result<()>{Err(E_NOTIMPL.into())}
    fn OnMenuSelect(&self,_:u32)->Result<()>{Err(E_NOTIMPL.into())}
    // The shell owns the fixed profile mark; this single button switches its glyph.
    fn GetIcon(&self)->Result<HICON>{icon_for_mode(self.english())}
    fn GetText(&self)->Result<BSTR>{Ok(BSTR::from(if self.english(){"英"}else{"中"}))}
}
impl ITfSource_Impl for Button_Impl {
    fn AdviseSink(&self,iid:*const GUID,sink:Ref<IUnknown>)->Result<u32>{
        if iid.is_null(){return Err(E_POINTER.into());}
        if unsafe{*iid}!=ITfLangBarItemSink::IID{return Err(E_NOINTERFACE.into());}
        let input=self.input.upgrade().ok_or(E_NOINTERFACE)?;
        let sink=sink.as_ref().ok_or(E_POINTER)?.cast()?;
        let mut slot=input.mode_updates.sink.borrow_mut();
        if slot.is_some(){return Err(E_INVALIDARG.into());}
        *slot=Some(sink);
        Ok(1)
    }
    fn UnadviseSink(&self,cookie:u32)->Result<()>{
        if cookie!=1{return Err(E_INVALIDARG.into());}
        if let Some(input)=self.input.upgrade(){input.mode_updates.disconnect();}
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::{Graphics::Gdi::{DeleteObject,GetBitmapBits},UI::WindowsAndMessaging::{DestroyIcon,GetIconInfo,ICONINFO}};
    #[implement(ITfLangBarItemSink)]
    struct TestSink(Rc<Cell<u32>>);
    impl ITfLangBarItemSink_Impl for TestSink_Impl {
        fn OnUpdate(&self,flags:u32)->Result<()>{self.0.set(flags);Ok(())}
    }
    fn pixels(icon:HICON)->Result<Vec<u8>>{
        assert!(!icon.0.is_null(),"the mode glyph must be a visible native icon");
        let mut info=ICONINFO::default();
        unsafe {
            let result=GetIconInfo(icon,&mut info);
            let destroyed=DestroyIcon(icon);
            result?;
            let len=GetBitmapBits(info.hbmColor,0,std::ptr::null_mut());
            let mut bytes=vec![0u8;len.max(0) as usize];
            let copied=if len>0 {GetBitmapBits(info.hbmColor,len,bytes.as_mut_ptr().cast())}else{0};
            let _=DeleteObject(info.hbmMask.into());
            let _=DeleteObject(info.hbmColor.into());
            destroyed?;
            assert!(copied>0 && copied==len && bytes.iter().any(|b|*b!=0),"the native icon must contain color pixels");
            Ok(bytes)
        }
    }
    #[test]
    fn same_button_switches_between_chinese_and_english_glyphs()->Result<()> {
        crate::test_host::run_in_thread(IS_DEFAULT,false,0,|manager,_,tid,_| {
        let input=Rc::new(Input::default());
        let context=Rc::new(ClickContext { manager: manager.clone(), tid, active: Cell::new(true) });
        let item=button(&input,Rc::downgrade(&context));
        unsafe {
            let mut info=TF_LANGBARITEMINFO::default();
            item.GetInfo(&mut info)?;
            assert_eq!(info.guidItem,GUID_LBI_INPUTMODE);
            let zh=pixels(item.GetIcon()?)?;
            assert_eq!(item.GetText()?.to_string(),"中");
            let updates=Rc::new(Cell::new(0));
            let sink:ITfLangBarItemSink=TestSink(updates.clone()).into();
            let source:ITfSource=item.cast()?;
            let cookie=source.AdviseSink(&ITfLangBarItemSink::IID,&sink)?;
            item.OnClick(TF_LBI_CLK_RIGHT,POINT::default(),std::ptr::null())?;
            assert!(!input.english());
            assert_eq!(updates.get(),0);
            input.switch_mode(None);
            assert!(input.english());
            assert_ne!(updates.get() & TF_LBI_ICON,0);
            assert_eq!(item.GetText()?.to_string(),"英");
            assert_ne!(pixels(item.GetIcon()?)?,zh);
            updates.set(0);
            item.OnClick(TF_LBI_CLK_LEFT,POINT::default(),std::ptr::null())?;
            assert_ne!(updates.get() & TF_LBI_ICON,0);
            assert_eq!(item.GetText()?.to_string(),"中");
            assert_eq!(pixels(item.GetIcon()?)?,zh);
            source.UnadviseSink(cookie)?;
        }
        Ok(())
        })
    }
}