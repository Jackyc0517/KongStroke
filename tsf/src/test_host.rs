//! A private, in-memory TSF document used only by the Windows unit-test binary.
use crate::{service::commit, state::{State, interpret}};
use std::{cell::{Cell, RefCell}, mem::ManuallyDrop, ptr::null_mut, rc::Rc};
use windows::Win32::Foundation::{E_INVALIDARG, E_NOTIMPL, E_POINTER, HWND, POINT, RECT, S_OK};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemAlloc, CoUninitialize, FORMATETC, IDataObject};
use windows::Win32::System::Variant::{VARIANT, VARIANT_0, VARIANT_0_0, VARIANT_0_0_0, VT_UNKNOWN};
use windows::Win32::UI::TextServices::*;
use windows::core::{BOOL, BSTR, GUID, HRESULT, IUnknown, IUnknownImpl, Interface, PCWSTR, PWSTR, Ref, Result, implement};

// Override only the property HRESULT and host classification in the private Windows fixture.
thread_local! {
    pub(crate) static NOTEPAD_CASE: Cell<(Option<HRESULT>, bool)> = const { Cell::new((None, false)) };
    static SCOPE_ON_WRITE: Cell<bool> = const { Cell::new(false) };
    pub(crate) static DROP_DRAFT_ON_FINISH: Cell<bool> = const { Cell::new(false) };
}

#[implement(ITextStoreACP, ITfInputScope)]
struct Store {
    text: Rc<RefCell<Vec<u16>>>,
    selection: Cell<TS_SELECTION_ACP>,
    sink: RefCell<Option<ITextStoreACPSink>>,
    pending_scope: Cell<bool>,
    scope: InputScope,
    readonly: bool,
    hwnd: HWND,
}

impl Store_Impl {
    fn range(&self, start: i32, end: i32) -> Result<std::ops::Range<usize>> {
        let len = self.text.borrow().len();
        if start < 0 || end < start || end as usize > len { return Err(TS_E_INVALIDPOS.into()); }
        Ok(start as usize..end as usize)
    }
    fn replace(&self, start: i32, end: i32, pch: PCWSTR, count: u32) -> Result<TS_TEXTCHANGE> {
        if self.readonly { return Err(windows::Win32::Foundation::E_ACCESSDENIED.into()); }
        let range = self.range(start, end)?;
        if count > 64 || (pch.is_null() && count > 0) { return Err(E_INVALIDARG.into()); }
        let input = if count == 0 { &[] } else { unsafe { std::slice::from_raw_parts(pch.0, count as usize) } };
        self.text.borrow_mut().splice(range, input.iter().copied());
        let caret = start + count as i32;
        self.selection.set(TS_SELECTION_ACP { acpStart: caret, acpEnd: caret, style: TS_SELECTIONSTYLE { ase: TS_AE_NONE, ..Default::default() } });
        Ok(TS_TEXTCHANGE { acpStart: start, acpOldEnd: end, acpNewEnd: caret })
    }
    fn ask_scope(&self, count: u32, ids: *const GUID) {
        let wanted = count > 0 && !ids.is_null() && unsafe { std::slice::from_raw_parts(ids, count as usize) }.contains(&GUID_PROP_INPUTSCOPE);
        self.pending_scope.set(wanted);
    }
}

impl ITextStoreACP_Impl for Store_Impl {
    fn AdviseSink(&self, _: *const GUID, sink: Ref<IUnknown>, _: u32) -> Result<()> {
        *self.sink.borrow_mut() = Some(sink.as_ref().ok_or(E_POINTER)?.cast()?);
        Ok(())
    }
    fn UnadviseSink(&self, _: Ref<IUnknown>) -> Result<()> { self.sink.borrow_mut().take(); Ok(()) }
    fn RequestLock(&self, flags: u32) -> Result<HRESULT> {
        if flags & TS_LF_READWRITE.0 == TS_LF_READWRITE.0 && SCOPE_ON_WRITE.replace(false) {
            NOTEPAD_CASE.set((Some(windows::Win32::Foundation::E_FAIL),true));
        }
        let sink = self.sink.borrow().clone().ok_or(E_UNEXPECTED_STORE)?;
        Ok(unsafe { sink.OnLockGranted(TEXT_STORE_LOCK_FLAGS(flags)) }.map(|_| S_OK).unwrap_or_else(|e| e.code()))
    }
    fn GetStatus(&self) -> Result<TS_STATUS> { Ok(TS_STATUS { dwDynamicFlags: if self.readonly { TS_SD_READONLY } else { 0 }, dwStaticFlags: 0 }) }
    fn QueryInsert(&self, start: i32, end: i32, _: u32, a: *mut i32, b: *mut i32) -> Result<()> {
        self.range(start, end)?;
        unsafe { if !a.is_null() { a.write(start); } if !b.is_null() { b.write(end); } }
        Ok(())
    }
    fn GetSelection(&self, index: u32, count: u32, dest: *mut TS_SELECTION_ACP, fetched: *mut u32) -> Result<()> {
        if fetched.is_null() { return Err(E_POINTER.into()); }
        let present = count != 0 && !dest.is_null() && (index == 0 || index == TF_DEFAULT_SELECTION);
        unsafe { fetched.write(u32::from(present)); if present { dest.write(self.selection.get()); } }
        Ok(())
    }
    fn SetSelection(&self, count: u32, src: *const TS_SELECTION_ACP) -> Result<()> {
        if count != 1 || src.is_null() { return Err(E_INVALIDARG.into()); }
        let selected = unsafe { *src };
        self.range(selected.acpStart, selected.acpEnd)?;
        self.selection.set(selected);
        Ok(())
    }
    fn GetText(&self, start: i32, end: i32, plain: PWSTR, capacity: u32, written: *mut u32, run: *mut TS_RUNINFO, runs: u32, run_count: *mut u32, next: *mut i32) -> Result<()> {
        let end = if end == -1 { self.text.borrow().len() as i32 } else { end };
        let range = self.range(start, end)?;
        let active = !plain.is_null() && capacity > 0;
        let n = if active { range.len().min(capacity as usize) } else { range.len() };
        unsafe {
            if active { std::ptr::copy_nonoverlapping(self.text.borrow()[range].as_ptr(), plain.0, n); }
            if !written.is_null() { written.write(if active { n as u32 } else { 0 }); }
            let has_run = !run.is_null() && runs > 0 && n > 0;
            if has_run { run.write(TS_RUNINFO { uCount: n as u32, r#type: TS_RT_PLAIN }); }
            if !run_count.is_null() { run_count.write(u32::from(has_run)); }
            if !next.is_null() { next.write(start + n as i32); }
        }
        Ok(())
    }
    fn SetText(&self, _: u32, start: i32, end: i32, text: &PCWSTR, n: u32) -> Result<TS_TEXTCHANGE> { self.replace(start, end, *text, n) }
    fn GetFormattedText(&self, _: i32, _: i32) -> Result<IDataObject> { Err(E_NOTIMPL.into()) }
    fn GetEmbedded(&self, _: i32, _: *const GUID, _: *const GUID) -> Result<IUnknown> { Err(E_NOTIMPL.into()) }
    fn QueryInsertEmbedded(&self, _: *const GUID, _: *const FORMATETC) -> Result<BOOL> { Ok(false.into()) }
    fn InsertEmbedded(&self, _: u32, _: i32, _: i32, _: Ref<IDataObject>) -> Result<TS_TEXTCHANGE> { Err(E_NOTIMPL.into()) }
    fn InsertTextAtSelection(&self, flags: u32, text: &PCWSTR, n: u32, a: *mut i32, b: *mut i32, changes: *mut TS_TEXTCHANGE) -> Result<()> {
        let sel = self.selection.get();
        let change = if flags & TS_IAS_QUERYONLY != 0 {
            TS_TEXTCHANGE { acpStart: sel.acpStart, acpOldEnd: sel.acpEnd, acpNewEnd: sel.acpStart + n as i32 }
        } else { self.replace(sel.acpStart, sel.acpEnd, *text, n)? };
        unsafe { if !a.is_null() { a.write(change.acpStart); } if !b.is_null() { b.write(change.acpNewEnd); } if !changes.is_null() { changes.write(change); } }
        Ok(())
    }
    fn InsertEmbeddedAtSelection(&self, _: u32, _: Ref<IDataObject>, _: *mut i32, _: *mut i32, _: *mut TS_TEXTCHANGE) -> Result<()> { Err(E_NOTIMPL.into()) }
    fn RequestSupportedAttrs(&self, _: u32, n: u32, ids: *const GUID) -> Result<()> { self.ask_scope(n, ids); Ok(()) }
    fn RequestAttrsAtPosition(&self, _: i32, n: u32, ids: *const GUID, _: u32) -> Result<()> { self.ask_scope(n, ids); Ok(()) }
    fn RequestAttrsTransitioningAtPosition(&self, _: i32, n: u32, ids: *const GUID, _: u32) -> Result<()> { self.ask_scope(n, ids); Ok(()) }
    fn FindNextAttrTransition(&self, _: i32, stop: i32, _: u32, _: *const GUID, _: u32, next: *mut i32, found: *mut BOOL, offset: *mut i32) -> Result<()> {
        unsafe { if !next.is_null() { next.write(stop); } if !found.is_null() { found.write(false.into()); } if !offset.is_null() { offset.write(0); } }
        Ok(())
    }
    fn RetrieveRequestedAttrs(&self, count: u32, vals: *mut TS_ATTRVAL, fetched: *mut u32) -> Result<()> {
        if fetched.is_null() { return Err(E_POINTER.into()); }
        let present = count > 0 && !vals.is_null() && self.pending_scope.replace(false);
        if present {
            let scope: ITfInputScope = self.to_interface();
            let scope: IUnknown = scope.into();
            let nested = VARIANT_0_0 { vt: VT_UNKNOWN, wReserved1: 0, wReserved2: 0, wReserved3: 0, Anonymous: VARIANT_0_0_0 { punkVal: ManuallyDrop::new(Some(scope)) } };
            let value = VARIANT { Anonymous: VARIANT_0 { Anonymous: ManuallyDrop::new(nested) } };
            unsafe { vals.write(TS_ATTRVAL { idAttr: GUID_PROP_INPUTSCOPE, dwOverlapId: 0, varValue: value }); }
        }
        unsafe { fetched.write(u32::from(present)); }
        Ok(())
    }
    fn GetEndACP(&self) -> Result<i32> { Ok(self.text.borrow().len() as i32) }
    fn GetActiveView(&self) -> Result<u32> { Ok(1) }
    fn GetACPFromPoint(&self, _: u32, _: *const POINT, _: u32) -> Result<i32> { Err(TS_E_NOLAYOUT.into()) }
    fn GetTextExt(&self, _: u32, _: i32, _: i32, rect: *mut RECT, clipped: *mut BOOL) -> Result<()> {
        if self.hwnd.0.is_null() { return Err(TS_E_NOLAYOUT.into()); }
        if rect.is_null() || clipped.is_null() { return Err(E_POINTER.into()); }
        unsafe { rect.write(RECT {left:230,top:210,right:232,bottom:231}); clipped.write(false.into()); }
        Ok(())
    }
    fn GetScreenExt(&self, _: u32) -> Result<RECT> { Err(TS_E_NOLAYOUT.into()) }
    fn GetWnd(&self, _: u32) -> Result<HWND> { Ok(self.hwnd) }
}
const E_UNEXPECTED_STORE: HRESULT = windows::Win32::Foundation::E_UNEXPECTED;

impl ITfInputScope_Impl for Store_Impl {
    fn GetInputScopes(&self, out: *mut *mut InputScope, n: *mut u32) -> Result<()> {
        if out.is_null() || n.is_null() { return Err(E_POINTER.into()); }
        let value = unsafe { CoTaskMemAlloc(std::mem::size_of::<InputScope>()) }.cast::<InputScope>();
        if value.is_null() { return Err(windows::Win32::Foundation::E_OUTOFMEMORY.into()); }
        unsafe { value.write(self.scope); out.write(value); n.write(1); }
        Ok(())
    }
    fn GetPhrase(&self, _: *mut *mut BSTR, _: *mut u32) -> Result<()> { Err(E_NOTIMPL.into()) }
    fn GetRegularExpression(&self) -> Result<BSTR> { Err(E_NOTIMPL.into()) }
    fn GetSRGS(&self) -> Result<BSTR> { Err(E_NOTIMPL.into()) }
    fn GetXML(&self) -> Result<BSTR> { Err(E_NOTIMPL.into()) }
}

struct Apartment;
impl Drop for Apartment { fn drop(&mut self) { unsafe { CoUninitialize(); } } }

fn run_in_doc(scope: InputScope, readonly: bool, f: impl FnOnce(&ITfContext, u32, &Rc<RefCell<Vec<u16>>>)) -> Result<()> {
    run_in_thread(scope, readonly, 0, |_, ctx, tid, text| { f(ctx, tid, text); Ok(()) })
}

pub(crate) fn run_in_thread(scope: InputScope, readonly: bool, flags: u32, f: impl FnOnce(&ITfThreadMgr, &ITfContext, u32, &Rc<RefCell<Vec<u16>>>) -> Result<()>) -> Result<()> {
    run_in_window(scope, readonly, flags, HWND(null_mut()), f)
}

fn run_in_window(scope: InputScope, readonly: bool, flags: u32, hwnd: HWND, f: impl FnOnce(&ITfThreadMgr, &ITfContext, u32, &Rc<RefCell<Vec<u16>>>) -> Result<()>) -> Result<()> {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let _apt = Apartment;
        let manager: ITfThreadMgr = CoCreateInstance(&CLSID_TF_ThreadMgr, None::<&IUnknown>, CLSCTX_INPROC_SERVER)?;
        let extended: ITfThreadMgrEx = manager.cast()?;
        let mut tid = 0;
        extended.ActivateEx(&mut tid, flags | TF_TMAE_NOACTIVATETIP | TF_TMAE_NOACTIVATEKEYBOARDLAYOUT)?;
        let doc = manager.CreateDocumentMgr()?;
        let text = Rc::new(RefCell::new(Vec::new()));
        let store: ITextStoreACP = Store { text: text.clone(), selection: Cell::default(), sink: RefCell::default(), pending_scope: Cell::default(), scope, readonly, hwnd }.into();
        let (mut ctx, mut cookie) = (None, 0);
        doc.CreateContext(tid, 0, &store, &mut ctx, &mut cookie)?;
        let ctx = ctx.ok_or(E_POINTER)?;
        doc.Push(&ctx)?;
        let result = f(&manager, &ctx, tid, &text);
        let pop = doc.Pop(TF_POPF_ALL);
        let deactivate = manager.Deactivate();
        result.and(pop).and(deactivate)
    }
}

#[test]
fn notepad_scope_error_allows_only_verified_editable_body() -> Result<()> {
    use windows::Win32::Foundation::{E_ACCESSDENIED, E_FAIL, WPARAM};
    for (scope, error, trusted_body, readonly, should_write) in [
        (IS_DEFAULT,   Some(E_FAIL), true,  false, true),
        (IS_DEFAULT,   Some(E_FAIL), false, false, false),
        (IS_DEFAULT,   Some(E_FAIL), true,  true,  false),
        (IS_DEFAULT,   Some(E_ACCESSDENIED), true, false, false),
        (IS_PASSWORD,  None, true, false, false),
        (IS_PRIVATE,   None, true, false, false),
    ] {
        run_in_thread(scope, readonly, TF_TMAE_UIELEMENTENABLEDONLY, |manager, ctx, tid, text| {
            NOTEPAD_CASE.set((error, trusted_body));
            struct Reset;
            impl Drop for Reset { fn drop(&mut self) { NOTEPAD_CASE.set((None, false)); } }
            let _reset = Reset;
            let service = crate::service::TextService::attach_private_test_store(manager, tid, TF_TMF_UIELEMENTENABLEDONLY)?;
            service.set_test_input_options(false, 0);
            let tip: ITfTextInputProcessor = service.into();
            let keys: ITfKeyEventSink = tip.cast()?;
            unsafe {
                for vk in [0xbc, b'I' as usize, b'K' as usize, b'U' as usize, b'I' as usize, 0x20] {
                    let vk = WPARAM(vk);
                    assert_eq!(keys.OnTestKeyDown(ctx, vk, Default::default())?.as_bool(), should_write,
                        "test key, error {error:?}, body {trusted_body}, readonly {readonly}, scope {}", scope.0);
                    assert_eq!(keys.OnKeyDown(ctx, vk, Default::default())?.as_bool(), should_write);
                }
                tip.Deactivate()?;
            }
            assert_eq!(String::from_utf16_lossy(&text.borrow()), if should_write { "，中" } else { "" });
            Ok(())
        })?;
    }
    Ok(())
}

#[test]
fn paging_after_scope_becomes_unverified_drops_personal_order() -> Result<()> {
    use crate::service::TextService;
    use windows::Win32::Foundation::{E_FAIL, WPARAM};
    with_prefix_learner("ScopeDuringPaging",|learner| {
        let baseline=hk_stroke_preview::candidates("251",crate::state::SEARCH_LIMIT);
        learner.record_confirmed("251",'曰',false);
        run_in_thread(IS_DEFAULT,false,TF_TMAE_UIELEMENTENABLEDONLY,|manager,ctx,tid,_| {
            let _reset=ResetScopeFixture;
            let service=TextService::attach_private_test_store(manager,tid,TF_TMF_UIELEMENTENABLEDONLY)?;
            service.set_test_input_options(false,0);
            service.set_test_learner(learner);
            let input=service.private_test_input();
            let tip:ITfTextInputProcessor=service.into();
            let keys:ITfKeyEventSink=tip.cast()?;
            let send=|vk| unsafe{keys.OnKeyDown(ctx,WPARAM(vk),Default::default())};
            for &vk in b"IKU" {assert!(send(vk as usize)?.as_bool());}
            assert_ne!(input.private_test_matches(),baseline);
            NOTEPAD_CASE.set((Some(E_FAIL),true));
            assert!(send(0x22)?.as_bool()); // PageDown in the same ITfContext
            assert!(input.private_test_matches()==baseline,"paging must not republish a personalized list");
            unsafe{tip.Deactivate()?;}
            Ok(())
        })
    })
}

struct ResetScopeFixture;
impl Drop for ResetScopeFixture {
    fn drop(&mut self){NOTEPAD_CASE.set((None,false)); SCOPE_ON_WRITE.set(false);}
}

fn with_prefix_learner<T>(label:&str,f:impl FnOnce(crate::learning::Learner)->Result<T>)->Result<T> {
    #[link(name="advapi32")]
    unsafe extern "system"{fn RegDeleteTreeW(key:isize,path:PCWSTR)->i32;}
    struct Cleanup(PCWSTR);
    impl Drop for Cleanup{fn drop(&mut self){unsafe{RegDeleteTreeW(0x80000001u32 as i32 as isize,self.0);}}}
    let path=format!(r"Software\KongStrokePrefixHostTest-{label}-{}",std::process::id());
    let prefs:Vec<u16>=path.encode_utf16().chain([0]).collect();
    let counts:Vec<u16>=format!(r"{path}\Counts").encode_utf16().chain([0]).collect();
    let _cleanup=Cleanup(PCWSTR(prefs.as_ptr()));
    f(crate::learning::Learner::fixture(PCWSTR(prefs.as_ptr()),PCWSTR(counts.as_ptr())))
}

#[test]
fn candidate_committed_after_scope_changes_at_write_lock_is_not_learned() -> Result<()> {
    use crate::service::TextService;
    use windows::Win32::Foundation::{E_FAIL, WPARAM};
    with_prefix_learner("ScopeDuringWrite",|learner| {
        run_in_thread(IS_DEFAULT,false,TF_TMAE_UIELEMENTENABLEDONLY,|manager,ctx,tid,text| {
            let _reset=ResetScopeFixture;
            let service=TextService::attach_private_test_store(manager,tid,TF_TMF_UIELEMENTENABLEDONLY)?;
            service.set_test_input_options(false,0);
            service.set_test_learner(learner);
            let tip:ITfTextInputProcessor=service.into();
            let keys:ITfKeyEventSink=tip.cast()?;
            let send=|vk| unsafe{keys.OnKeyDown(ctx,WPARAM(vk),Default::default())};
            for &vk in b"IKU" {assert!(send(vk as usize)?.as_bool());}
            let baseline=hk_stroke_preview::candidates("251",crate::state::PAGE_SIZE);
            let (index,&chosen)=baseline.iter().enumerate().find(|(_,ch)|!hk_stroke_preview::is_exact_character("251",**ch)).unwrap();
            SCOPE_ON_WRITE.set(true);
            assert!(send(0x31+index)?.as_bool());
            assert_eq!(NOTEPAD_CASE.get(),(Some(E_FAIL),true));
            assert_eq!(String::from_utf16(&text.borrow()).unwrap(),chosen.to_string());
            assert_eq!(learner.count(chosen),0,"the write session did not verify the scope for learning");
            unsafe{tip.Deactivate()?;}
            Ok(())
        })
    })
}

#[test]
fn personalized_selection_is_vetoed_if_scope_changes_at_the_write_lock() -> Result<()> {
    use crate::service::TextService;
    use windows::Win32::Foundation::{E_FAIL, WPARAM};
    with_prefix_learner("PersonalizedWrite",|learner| {
        learner.record_confirmed("251",'曰',false);
        run_in_thread(IS_DEFAULT,false,TF_TMAE_UIELEMENTENABLEDONLY,|manager,ctx,tid,text| {
            let _reset=ResetScopeFixture;
            let service=TextService::attach_private_test_store(manager,tid,TF_TMF_UIELEMENTENABLEDONLY)?;
            service.set_test_input_options(false,0);
            service.set_test_learner(learner);
            let input=service.private_test_input();
            let tip:ITfTextInputProcessor=service.into();
            let keys:ITfKeyEventSink=tip.cast()?;
            let send=|vk| unsafe{keys.OnKeyDown(ctx,WPARAM(vk),Default::default())};
            let base=hk_stroke_preview::candidates("251",crate::state::PAGE_SIZE);
            let index=base.iter().position(|&ch| !hk_stroke_preview::is_exact_character("251",ch)).unwrap();
            assert_ne!(base[index],'曰');
            for &vk in b"IKU" {assert!(send(vk as usize)?.as_bool());}
            assert_eq!(input.private_test_matches()[index],'曰');
            SCOPE_ON_WRITE.set(true);
            let handled=send(0x31+index)?.as_bool();
            assert_eq!(NOTEPAD_CASE.get(),(Some(E_FAIL),true));
            assert!(text.borrow().is_empty(),"do not insert a stale personalized choice or the wrong base candidate");
            assert!(!handled);
            assert_eq!(learner.count('曰'),1);
            for &vk in b"IKU" {assert!(send(vk as usize)?.as_bool());}
            assert_eq!(input.private_test_matches()[index],base[index]);
            assert!(send(0x31+index)?.as_bool());
            assert_eq!(String::from_utf16(&text.borrow()).unwrap(),base[index].to_string());
            unsafe{tip.Deactivate()?;}
            Ok(())
        })
    })
}

#[test]
fn terminated_draft_does_not_commit_or_increment_learning() -> Result<()> {
    use crate::service::TextService;
    use windows::Win32::Foundation::WPARAM;
    with_prefix_learner("LostDraft",|learner| {
        run_in_thread(IS_DEFAULT,false,TF_TMAE_UIELEMENTENABLEDONLY,|manager,ctx,tid,text| {
            let service=TextService::attach_private_test_store(manager,tid,TF_TMF_UIELEMENTENABLEDONLY)?;
            service.set_test_input_options(false,0);
            service.set_test_learner(learner);
            let tip:ITfTextInputProcessor=service.into();
            let keys:ITfKeyEventSink=tip.cast()?;
            let send=|vk| unsafe{keys.OnKeyDown(ctx,WPARAM(vk),Default::default())};
            for &vk in b"IKU" {assert!(send(vk as usize)?.as_bool());}
            let baseline=hk_stroke_preview::candidates("251",crate::state::PAGE_SIZE);
            let (index,&chosen)=baseline.iter().enumerate().find(|(_,ch)|!hk_stroke_preview::is_exact_character("251",**ch)).unwrap();
            DROP_DRAFT_ON_FINISH.set(true);
            let handled=send(0x31+index)?.as_bool();
            assert!(!DROP_DRAFT_ON_FINISH.replace(false),"fixture must reach the write session");
            assert!(!String::from_utf16(&text.borrow()).unwrap().contains(chosen));
            assert_eq!(learner.count(chosen),0,"a lost draft did not commit the candidate");
            assert!(!handled);
            unsafe{tip.Deactivate()?;}
            Ok(())
        })
    })
}

#[test]
fn prefix_pick_learns_for_the_next_composition_but_not_for_an_unknown_scope() -> Result<()> {
    use crate::{learning::Learner, service::TextService};
    use hk_stroke_preview::{candidates, is_exact_character};
    use windows::Win32::Foundation::{E_FAIL, WPARAM};
    use windows::core::PCWSTR;
    #[link(name="advapi32")]
    unsafe extern "system"{fn RegDeleteTreeW(key:isize,path:PCWSTR)->i32;}
    struct Cleanup(PCWSTR);
    impl Drop for Cleanup{fn drop(&mut self){unsafe{RegDeleteTreeW(0x80000001u32 as i32 as isize,self.0);}}}
    let path=format!(r"Software\KongStrokePrefixHostTest-{}",std::process::id());
    let prefs:Vec<u16>=path.encode_utf16().chain([0]).collect();
    let counts:Vec<u16>=format!(r"{path}\Counts").encode_utf16().chain([0]).collect();
    let _cleanup=Cleanup(PCWSTR(prefs.as_ptr()));
    let learner=Learner::fixture(PCWSTR(prefs.as_ptr()),PCWSTR(counts.as_ptr()));
    let baseline=candidates("251",crate::state::SEARCH_LIMIT);
    let exact=baseline.iter().take_while(|&&ch|is_exact_character("251",ch)).count();
    let target=exact+1;
    assert!(exact>0 && target<crate::state::PAGE_SIZE);
    let chosen=baseline[target];
    assert!(!is_exact_character("251",chosen));
    for trusted in [true,false] {
        run_in_thread(IS_DEFAULT,false,TF_TMAE_UIELEMENTENABLEDONLY,|manager,ctx,tid,text| {
            if !trusted {NOTEPAD_CASE.set((Some(E_FAIL),true));}
            struct Reset;
            impl Drop for Reset{fn drop(&mut self){NOTEPAD_CASE.set((None,false));}}
            let _reset=Reset;
            assert_eq!(crate::service::learning_allowed(ctx,tid),trusted);
            let service=TextService::attach_private_test_store(manager,tid,TF_TMF_UIELEMENTENABLEDONLY)?;
            service.set_test_input_options(false,0);
            service.set_test_learner(learner);
            let input=service.private_test_input();
            let tip:ITfTextInputProcessor=service.into();
            let keys:ITfKeyEventSink=tip.cast()?;
            let send=|vk| unsafe{keys.OnKeyDown(ctx,WPARAM(vk),Default::default())};
            for &vk in b"IKU" {assert!(send(vk as usize)?.as_bool());}
            // Even after an earlier learned choice, an unverified scope gets the base order.
            assert_eq!(input.private_test_matches(),baseline);
            assert!(send(0x31+target)?.as_bool());
            assert_eq!(String::from_utf16(&text.borrow()).unwrap(),chosen.to_string());
            assert_eq!(learner.count(chosen),1,"only the eligible host may count this commit");
            for &vk in b"IKU" {assert!(send(vk as usize)?.as_bool());}
            let next=input.private_test_matches();
            assert_eq!(&next[..exact],&baseline[..exact]);
            assert_eq!(next[exact],if trusted{chosen}else{baseline[exact]});
            unsafe{tip.Deactivate()?;}
            Ok(())
        })?;
    }
    Ok(())
}

#[test]
fn inserts_uiojkl_candidate_into_real_tsf_text_store() -> Result<()> {
    run_in_doc(IS_DEFAULT, false, |ctx, tid, text| {
        let mut state = State::default();
        for vk in b"IKUI" { state.apply(interpret(*vk as usize).unwrap()); }
        let ch = state.selected(0).unwrap();
        commit(ctx, tid, ch).expect("write edit session via Windows TSF");
        assert_eq!(String::from_utf16(&text.borrow()).unwrap(), "中");
        println!("PASS: Windows TSF document read-back = 中");
    })
}

#[test]
fn flipped_layout_chinese_punctuation_and_english_passthrough_use_the_real_sink() -> Result<()> {
    use crate::service::TextService;
    use windows::Win32::Foundation::WPARAM;
    run_in_thread(IS_DEFAULT,false,TF_TMAE_UIELEMENTENABLEDONLY,|manager,ctx,tid,text| {
        let service=TextService::attach_private_test_store(manager,tid,TF_TMF_UIELEMENTENABLEDONLY)?;
        service.set_test_input_options(true,1);
        let tip:ITfTextInputProcessor=service.into();
        let keys:ITfKeyEventSink=tip.cast()?;
        let send=|vk| unsafe {keys.OnKeyDown(ctx,WPARAM(vk),Default::default())};
        unsafe {
            for &key in b"KIJK " {assert!(send(key as usize)?.as_bool(),"flipped key {key}");}
            assert_eq!(String::from_utf16(&text.borrow()).unwrap(),"中");
            assert!(send(0xBC)?.as_bool());
            assert_eq!(String::from_utf16(&text.borrow()).unwrap(),"中，");
            for &key in b"KIJK" {assert!(send(key as usize)?.as_bool());}
            assert!(send(0xbe)?.as_bool());
            assert_eq!(String::from_utf16(&text.borrow()).unwrap(),"中，中。");
            // A generic Shift with the physical left scan code is how TSF can deliver it.
            let left=windows::Win32::Foundation::LPARAM(0x2a<<16);
            assert!(!keys.OnTestKeyDown(ctx,WPARAM(0x10),left)?.as_bool());
            assert!(!keys.OnTestKeyUp(ctx,WPARAM(0x10),left)?.as_bool());
            assert!(!keys.OnKeyUp(ctx,WPARAM(0x10),left)?.as_bool());
            for vk in [b'J' as usize,0xbc,0x20] {assert!(!send(vk)?.as_bool());}
            assert_eq!(String::from_utf16(&text.borrow()).unwrap(),"中，中。");
            tip.Deactivate()?;
        }
        Ok(())
    })
}

#[test]
fn actual_right_shift_release_switches_without_a_test_keyup() -> Result<()> {
    use crate::service::TextService;
    use windows::Win32::Foundation::{LPARAM,WPARAM};
    run_in_thread(IS_DEFAULT,false,TF_TMAE_UIELEMENTENABLEDONLY,|manager,ctx,tid,text| {
        let service=TextService::attach_private_test_store(manager,tid,TF_TMF_UIELEMENTENABLEDONLY)?;
        service.set_test_input_options(false,2);
        let tip:ITfTextInputProcessor=service.into();
        let keys:ITfKeyEventSink=tip.cast()?;
        let shift=WPARAM(0x10);
        let right=LPARAM(0x0036_0001);
        let up=LPARAM(0xc036_0001u32 as i32 as isize);
        let send=|vk| unsafe{keys.OnKeyDown(ctx,WPARAM(vk),LPARAM(1))};
        unsafe {
            for k in b"IKUI " {assert!(send(*k as usize)?.as_bool());}
            assert_eq!(String::from_utf16_lossy(&text.borrow()),"中");
            assert!(!keys.OnKeyDown(ctx,shift,right)?.as_bool());
            assert!(!keys.OnKeyUp(ctx,shift,up)?.as_bool());
            assert!(!send(b'I' as usize)?.as_bool(),"right Shift must enable English even without OnTestKeyUp");
            assert!(!send(0xbc)?.as_bool(),"English must pass punctuation through");
            // Both callbacks for the next release still switch exactly once.
            assert!(!keys.OnTestKeyDown(ctx,shift,right)?.as_bool());
            assert!(!keys.OnTestKeyUp(ctx,shift,up)?.as_bool());
            assert!(!keys.OnKeyUp(ctx,shift,up)?.as_bool());
            for k in b"IKUI " {assert!(send(*k as usize)?.as_bool());}
            assert_eq!(String::from_utf16_lossy(&text.borrow()),"中中");
            assert!(!keys.OnTestKeyDown(ctx,shift,right)?.as_bool());
            assert!(!keys.OnTestKeyDown(ctx,WPARAM(b'A' as usize),LPARAM(1))?.as_bool());
            assert!(!keys.OnTestKeyUp(ctx,shift,up)?.as_bool());
            assert!(!keys.OnKeyUp(ctx,shift,up)?.as_bool());
            for k in b"IKUI " {assert!(send(*k as usize)?.as_bool(),"Shift+A must not switch to English");}
            assert_eq!(String::from_utf16_lossy(&text.borrow()),"中中中");
            tip.Deactivate()?;
        }
        Ok(())
    })
}

#[test]
fn search_shift_reads_only_eligible_denied_preferences_and_keeps_edit_checks() -> Result<()> {
    use crate::service::TextService;
    use windows::Win32::{Foundation::{LPARAM, WPARAM}, System::Variant::{VARIANT, VT_I4}};
    use windows::core::GUID;

    // A private slot: never publish to the production shortcut compartment.
    const ID: GUID = GUID::from_u128(0xf0963c11_7a13_4117_bea1_da93b3ed6f38);
    const FLAGS: u32 = TF_TMF_UIELEMENTENABLEDONLY;
    struct Clear(ITfCompartmentMgr, u32);
    impl Drop for Clear {
        fn drop(&mut self) { let _ = unsafe { self.0.ClearCompartment(self.1, &ID) }; }
    }
    fn publish(compartment: &ITfCompartment, tid: u32, raw: i32) -> Result<()> {
        let mut value = VARIANT::default();
        let data = unsafe { &mut *value.Anonymous.Anonymous };
        data.vt = VT_I4;
        data.Anonymous.lVal = raw;
        unsafe { compartment.SetValue(tid, &value) }
    }
    fn tap(keys: &ITfKeyEventSink, ctx: &ITfContext, chord: bool) -> Result<()> {
        let shift = WPARAM(0x10);
        let down = LPARAM(0x002a_0001);
        let up = LPARAM(0xc02a_0001u32 as i32 as isize);
        unsafe {
            assert!(!keys.OnTestKeyDown(ctx, shift, down)?.as_bool());
            if chord {
                assert!(!keys.OnTestKeyDown(ctx, WPARAM(b'A' as usize), LPARAM(1))?.as_bool());
            }
            assert!(!keys.OnTestKeyUp(ctx, shift, up)?.as_bool());
            assert!(!keys.OnKeyUp(ctx, shift, up)?.as_bool());
        }
        Ok(())
    }

    run_in_thread(IS_SEARCH, false, TF_TMAE_UIELEMENTENABLEDONLY, |manager, ctx, tid, text| {
        let compartments = unsafe { manager.GetGlobalCompartment()? };
        let compartment = unsafe { compartments.GetCompartment(&ID)? };
        let _clear = Clear(compartments, tid);
        let publish = |raw| publish(&compartment, tid, raw);
        let service = TextService::attach_private_test_store(manager, tid, FLAGS)?;
        service.set_test_shortcut_source(manager, ID, true, Err(5));
        let tip: ITfTextInputProcessor = service.into();
        let keys: ITfKeyEventSink = tip.cast()?;
        let send = |key| unsafe { keys.OnKeyDown(ctx, WPARAM(key), LPARAM(1)) };
        let chinese = || unsafe { keys.OnTestKeyDown(ctx, WPARAM(b'I' as usize), LPARAM(1)) };
        publish(0x4b53_0021)?;
        tap(&keys, ctx, false)?;
        assert!(!send(b'I' as usize)?.as_bool(), "denied SearchHost must switch to English");
        tap(&keys, ctx, false)?;
        assert!(chinese()?.as_bool(), "second tap must restore Chinese exactly once");
        for raw in [0x4b53_0020, 0x4b53_0022, 1, 0x4b53_0024] {
            publish(raw)?;
            tap(&keys, ctx, false)?;
            assert!(chinese()?.as_bool(), "Off, wrong side and invalid values must not switch");
        }
        publish(0x4b53_0021)?;
        tap(&keys, ctx, true)?;
        assert!(chinese()?.as_bool(), "Shift+A must not switch");
        for key in b"IKUI " { assert!(send(*key as usize)?.as_bool()); }
        assert_eq!(String::from_utf16_lossy(&text.borrow()), "中");
        unsafe { tip.Deactivate()?; }

        for (host, registry) in [(false, Err(5)), (true, Err(2)), (true, Err(13)), (true, Ok(0))] {
            let service = TextService::attach_private_test_store(manager, tid, FLAGS)?;
            service.set_test_shortcut_source(manager, ID, host, registry);
            let tip: ITfTextInputProcessor = service.into();
            let keys: ITfKeyEventSink = tip.cast()?;
            tap(&keys, ctx, false)?;
            assert!(unsafe { keys.OnTestKeyDown(ctx, WPARAM(b'I' as usize), LPARAM(1))? }.as_bool());
            unsafe { tip.Deactivate()?; }
        }

        let service = TextService::attach_private_test_store(manager, tid, FLAGS | TF_TMF_SECUREMODE)?;
        service.set_test_shortcut_source(manager, ID, true, Err(5));
        assert!(!service.private_test_has_shortcut_source(), "secure mode must not attach the compartment");
        let tip: ITfTextInputProcessor = service.into();
        unsafe { tip.Deactivate()?; }
        Ok(())
    })?;

    for (scope, readonly) in [(IS_PASSWORD, false), (IS_PRIVATE, false), (IS_SEARCH, true)] {
        run_in_thread(scope, readonly, TF_TMAE_UIELEMENTENABLEDONLY, |manager, ctx, tid, _| {
            let compartments = unsafe { manager.GetGlobalCompartment()? };
            let compartment = unsafe { compartments.GetCompartment(&ID)? };
            let _clear = Clear(compartments, tid);
            publish(&compartment, tid, 0x4b53_0021)?;
            let service = TextService::attach_private_test_store(manager, tid, FLAGS)?;
            service.set_test_shortcut_source(manager, ID, true, Err(5));
            assert!(service.private_test_has_shortcut_source());
            let input = service.private_test_input();
            let tip: ITfTextInputProcessor = service.into();
            let keys: ITfKeyEventSink = tip.cast()?;
            tap(&keys, ctx, false)?;
            assert!(!input.english(), "protected context must not change mode");
            unsafe { tip.Deactivate()?; }
            Ok(())
        })?;
    }
    Ok(())
}

#[test]
fn uiless_thread_composes_and_commits_without_caret_geometry() -> Result<()> {
    run_in_thread(IS_SEARCH, false, TF_TMAE_UIELEMENTENABLEDONLY, |manager, ctx, tid, text| {
        let tip: ITfTextInputProcessor = crate::service::TextService::attach_private_test_store(manager, tid, TF_TMF_UIELEMENTENABLEDONLY)?.into();
        let _: ITfTextInputProcessorEx = tip.cast().expect("UI-less host must be able to activate the TIP");
        let keys: ITfKeyEventSink = tip.cast()?;
        unsafe {
            for key in b"IKUI " {
                let vk = windows::Win32::Foundation::WPARAM(*key as usize);
                assert!(keys.OnTestKeyDown(ctx, vk, Default::default())?.as_bool(), "test key {key}");
                assert!(keys.OnKeyDown(ctx, vk, Default::default())?.as_bool(), "key {key}");
            }
            assert_eq!(String::from_utf16(&text.borrow()).unwrap(), "中");
            tip.Deactivate()?;
        }
        Ok(())
    })
}

#[test]
fn inline_strokes_replace_only_the_composition_and_cancel_leaves_no_strokes() -> Result<()> {
    run_in_doc(IS_DEFAULT,false,|ctx,tid,text| {
        let draft=crate::draft::Draft::default();
        commit(ctx,tid,'前').unwrap();
        let read=|| String::from_utf16(&text.borrow()).unwrap();
        draft.update(ctx,tid,"丨乛").expect("start TSF draft");
        assert_eq!(read(),"前丨乛");
        draft.update(ctx,tid,"丨乛一丨").unwrap();
        assert_eq!(read(),"前丨乛一丨");
        draft.finish("中").unwrap();
        assert_eq!(read(),"前中");
        draft.update(ctx,tid,"丿一").unwrap();
        assert_eq!(read(),"前中丿一");
        draft.finish("").unwrap();
        assert_eq!(read(),"前中");
    })
}

#[test]
fn native_draft_does_not_start_in_password_or_readonly_fields() -> Result<()> {
    for (scope,readonly) in [(IS_PASSWORD,false),(IS_DEFAULT,true)] {
        run_in_doc(scope,readonly,|ctx,tid,text| {
            let draft=crate::draft::Draft::default();
            assert!(draft.update(ctx,tid,"丨乛").is_err());
            assert!(!draft.active());
            assert!(text.borrow().is_empty());
        })?;
    }
    Ok(())
}

#[test]
fn refuses_to_commit_in_password_scope() -> Result<()> {
    run_in_doc(IS_PASSWORD, false, |ctx, tid, text| {
        assert!(commit(ctx, tid, '中').is_err());
        assert!(text.borrow().is_empty());
    })
}

#[test]
fn refuses_to_commit_in_readonly_context() -> Result<()> {
    run_in_doc(IS_DEFAULT, true, |ctx, tid, text| {
        assert!(commit(ctx, tid, '中').is_err());
        assert!(text.borrow().is_empty());
    })
}

#[derive(Default)]
struct CandidateEvents {
    opened: Cell<u32>,
    closed: Cell<u32>,
    candidates: RefCell<Vec<String>>,
    id: Cell<Option<u32>>,
}

#[implement(ITfUIElementSink)]
struct CandidateSink { manager: ITfUIElementMgr, events: Rc<CandidateEvents> }

impl ITfUIElementSink_Impl for CandidateSink_Impl {
    fn BeginUIElement(&self, id: u32, show: *mut BOOL) -> Result<()> {
        if show.is_null() { return Err(E_POINTER.into()); }
        unsafe { show.write(false.into()); }
        self.events.id.set(Some(id));
        self.events.opened.set(self.events.opened.get() + 1);
        Ok(())
    }
    fn UpdateUIElement(&self, id: u32) -> Result<()> {
        unsafe {
            let element = self.manager.GetUIElement(id)?;
            assert!(!element.IsShown()?.as_bool());
            let list: ITfCandidateListUIElement = element.cast()?;
            let values = (0..list.GetCount()?).map(|i| list.GetString(i).map(|s| s.to_string())).collect::<Result<Vec<_>>>()?;
            *self.events.candidates.borrow_mut() = values;
        }
        Ok(())
    }
    fn EndUIElement(&self, id: u32) -> Result<()> {
        assert_eq!(self.events.id.replace(None), Some(id));
        self.events.closed.set(self.events.closed.get() + 1);
        Ok(())
    }
}

#[test]
fn immersive_search_draws_a_candidate_only_when_the_host_allows_it() -> Result<()> {
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows::core::w;
    unsafe {
        let owner=CreateWindowExW(WS_EX_NOACTIVATE,w!("STATIC"),w!("KongStroke TSF fixture"),WS_POPUP|WS_VISIBLE,200,180,420,210,None,None,None,None)?;
        let result=(|| -> Result<()> {
            for (flags,takeover,expected_visible) in [
                (TF_TMF_IMMERSIVEMODE,false,true),
                (TF_TMF_IMMERSIVEMODE,true,false),
                (TF_TMF_IMMERSIVEMODE|TF_TMF_UIELEMENTENABLEDONLY,false,false),
            ] {
                let manager_flags=if flags & TF_TMF_UIELEMENTENABLEDONLY != 0 { TF_TMAE_UIELEMENTENABLEDONLY } else { 0 };
                run_in_window(IS_SEARCH,false,manager_flags,owner,|manager,ctx,tid,text| {
                    let ui:ITfUIElementMgr=manager.cast()?;
                    let source:ITfSource=manager.cast()?;
                    let cookie=if takeover {
                        let sink:ITfUIElementSink=CandidateSink{manager:ui.clone(),events:Rc::default()}.into();
                        Some(source.AdviseSink(&ITfUIElementSink::IID,&sink)?)
                    }else{None};
                    let tip:ITfTextInputProcessor=crate::service::TextService::attach_private_test_store(manager,tid,flags)?.into();
                    let keys:ITfKeyEventSink=tip.cast()?;
                    for vk in b"IKUI" {assert!(keys.OnKeyDown(ctx,windows::Win32::Foundation::WPARAM(*vk as usize),Default::default())?.as_bool());}
                    let mut current=GetTopWindow(None).ok();
                    let mut visible=0;
                    while let Some(h)=current {
                        if GetWindow(h,GW_OWNER).ok()==Some(owner) && IsWindowVisible(h).as_bool() {
                            visible+=1;
                            assert!(GetWindowLongW(h,GWL_EXSTYLE) as u32 & WS_EX_NOACTIVATE.0 != 0);
                        }
                        current=GetWindow(h,GW_HWNDNEXT).ok();
                    }
                    // Inspect the UI element rather than guessing how the host renders its own list.
                    let enumerator=ui.EnumUIElements()?;
                    let mut elements=[None]; let mut fetched=0;
                    enumerator.Next(&mut elements, &mut fetched)?;
                    assert_eq!(fetched,1);
                    let element=elements[0].as_ref().unwrap();
                    let shown=element.IsShown()?.as_bool();
                    assert_eq!(shown,expected_visible,"immersive without UI-less flag must not discard native UI (flags={flags:#x}, takeover={takeover})");
                    // Glass may add an owned backdrop, so only require at least one when allowed.
                    assert_eq!(visible>0,expected_visible);
                    assert_eq!(element.cast::<ITfCandidateListUIElement>()?.GetString(0)?.to_string(),"中");
                    assert!(keys.OnKeyDown(ctx,windows::Win32::Foundation::WPARAM(0x20),Default::default())?.as_bool());
                    assert_eq!(String::from_utf16(&text.borrow()).unwrap(),"中");
                    tip.Deactivate()?;
                    if let Some(cookie)=cookie {source.UnadviseSink(cookie)?;}
                    Ok(())
                })?;
            }
            Ok(())
        })();
        let destroyed=DestroyWindow(owner);
        result.and(destroyed)
    }
}

// Run on an interactive Windows desktop: the hint must not appear over an
// unrelated foreground window, even when a TSF context can supply geometry.
#[test]
#[ignore = "requires an interactive foreground Windows desktop"]
fn mode_hint_follows_real_shift_and_honors_host_veto() -> Result<()> {
    use windows::Win32::{Foundation::{LPARAM, WPARAM}, UI::{Input::KeyboardAndMouse::{GetKeyboardState, SetKeyboardState, VK_MENU}, WindowsAndMessaging::*}};
    use windows::core::w;
    unsafe {
        let owner = CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), w!("KongStroke mode hint fixture"),
            WS_POPUP | WS_VISIBLE, 200, 180, 420, 210, None, None, None, None)?;
        let result = (|| -> Result<()> {
            let _ = SetForegroundWindow(owner);
            assert_eq!(GetForegroundWindow(), owner, "run on an unlocked interactive desktop");
            for (scope, readonly, flags, veto, visible) in [
                (IS_DEFAULT, false, 0, false, true),
                (IS_SEARCH, false, TF_TMF_IMMERSIVEMODE, false, true),
                (IS_SEARCH, false, TF_TMF_IMMERSIVEMODE, true, false),
                (IS_SEARCH, false, TF_TMF_UIELEMENTENABLEDONLY, false, false),
                (IS_PASSWORD, false, 0, false, false),
                (IS_PRIVATE, false, 0, false, false),
                (IS_DEFAULT, true, 0, false, false),
            ] {
                run_in_window(scope, readonly, 0, owner, |manager, ctx, tid, text| {
                    manager.SetFocus(&ctx.GetDocumentMgr()?)?;
                    let ui: ITfUIElementMgr = manager.cast()?;
                    let source: ITfSource = manager.cast()?;
                    let events = Rc::<CandidateEvents>::default();
                    let cookie = if veto {
                        let sink: ITfUIElementSink = CandidateSink { manager: ui, events: events.clone() }.into();
                        Some(source.AdviseSink(&ITfUIElementSink::IID, &sink)?)
                    } else { None };
                    let tip = crate::service::TextService::attach_private_test_store(manager, tid, flags)?;
                    tip.set_test_input_options(false, 1);
                    let input = tip.private_test_input();
                    let tip: ITfTextInputProcessor = tip.into();
                    let keys: ITfKeyEventSink = tip.cast()?;
                    let shift = WPARAM(0x10);
                    let left = LPARAM(0x2a << 16);
                    let hwnd = || {
                        let mut next = GetTopWindow(None).ok();
                        while let Some(h) = next {
                            if GetWindow(h, GW_OWNER).ok() == Some(owner) && IsWindowVisible(h).as_bool() { return Some(h); }
                            next = GetWindow(h, GW_HWNDNEXT).ok();
                        }
                        None
                    };
                    assert!(!keys.OnTestKeyDown(ctx, shift, left)?.as_bool());
                    assert!(!keys.OnTestKeyUp(ctx, shift, left)?.as_bool());
                    let first = hwnd();
                    assert_eq!(first.is_some(), visible, "scope={scope:?}, flags={flags:#x}, veto={veto}");
                    assert!(!keys.OnKeyUp(ctx, shift, left)?.as_bool());
                    assert_eq!(hwnd(), first, "duplicate Shift callback must not replace the hint");
                    assert_eq!(input.english(), !readonly && !matches!(scope, IS_PASSWORD | IS_PRIVATE));
                    if let Some(h) = first {
                        let style = GetWindowLongW(h, GWL_EXSTYLE) as u32;
                        assert_eq!(style & (WS_EX_NOACTIVATE | WS_EX_TRANSPARENT).0, (WS_EX_NOACTIVATE | WS_EX_TRANSPARENT).0);
                        assert_eq!(GetForegroundWindow(), owner);
                        keys.OnSetFocus(false)?;
                        assert_eq!(hwnd(), None);
                        // Click the real language-bar item callback, with no click
                        // point to reuse. It must use the freshly focused TSF caret.
                        crate::mode_button::click_for_test(manager,tid,&input)?;
                        assert!(!input.english());
                        assert!(hwnd().is_some());
                        let start=std::time::Instant::now();
                        while hwnd().is_some() && start.elapsed().as_millis()<1_500 {
                            let mut msg=MSG::default();
                            while PeekMessageW(&mut msg,None,WM_TIMER,WM_TIMER,PM_REMOVE).as_bool() {
                                DispatchMessageW(&msg);
                            }
                            std::thread::sleep(std::time::Duration::from_millis(10));
                        }
                        assert_eq!(hwnd(),None,"badge window must self-dismiss");
                        assert!(start.elapsed().as_millis()>=500);
                        input.set_test_shortcut(3);
                        let mut old=[0;256];
                        GetKeyboardState(&mut old)?;
                        let mut alt=[0;256];
                        alt[usize::from(VK_MENU.0)]=0x80;
                        SetKeyboardState(&alt)?;
                        let chord=(|| -> Result<_> {
                            let grave=WPARAM(0xc0);
                            let first=keys.OnKeyDown(ctx,grave,LPARAM(1<<29))?;
                            let shown=hwnd();
                            let repeat=keys.OnKeyDown(ctx,grave,LPARAM((1<<29)|(1<<30)))?;
                            Ok((first,shown,repeat))
                        })();
                        SetKeyboardState(&old)?;
                        let (first,shown,repeat)=chord?;
                        assert!(first.as_bool() && repeat.as_bool() && input.english());
                        assert!(shown.is_some());
                        assert_eq!(shown,hwnd(),"autorepeat must not replace the hint");
                    }
                    assert!(text.borrow().is_empty());
                    tip.Deactivate()?;
                    assert_eq!(hwnd(),None);
                    if let Some(cookie) = cookie {
                        assert_eq!((events.opened.get(), events.closed.get()), (1, 1));
                        source.UnadviseSink(cookie)?;
                    }
                    Ok(())
                })?;
            }
            Ok(())
        })();
        result.and(DestroyWindow(owner))
    }
}

#[test]
fn mode_button_switch_without_layout_does_not_publish_a_hint() -> Result<()> {
    run_in_thread(IS_DEFAULT,false,0,|manager,ctx,tid,text| unsafe {
        manager.SetFocus(&ctx.GetDocumentMgr()?)?;
        let input=Rc::new(crate::service::Input::default());
        crate::mode_button::click_for_test(manager,tid,&input)?;
        assert!(input.english());
        let mut elements=[None];
        let mut fetched=0;
        manager.cast::<ITfUIElementMgr>()?.EnumUIElements()?.Next(&mut elements,&mut fetched)?;
        assert_eq!(fetched,0);
        assert!(text.borrow().is_empty());
        Ok(())
    })
}

#[test]
fn numpad_selects_current_page_and_passes_through_outside_candidates() -> Result<()> {
    run_in_thread(IS_SEARCH, false, TF_TMAE_UIELEMENTENABLEDONLY, |manager,ctx,tid,text| {
        use windows::Win32::Foundation::WPARAM;
        let ui:ITfUIElementMgr=manager.cast()?;
        let source:ITfSource=manager.cast()?;
        let events=Rc::new(CandidateEvents::default());
        let sink:ITfUIElementSink=CandidateSink{manager:ui.clone(),events:events.clone()}.into();
        let cookie=unsafe{source.AdviseSink(&ITfUIElementSink::IID,&sink)?};
        let tip:ITfTextInputProcessor=crate::service::TextService::attach_private_test_store(manager,tid,TF_TMF_UIELEMENTENABLEDONLY)?.into();
        let keys:ITfKeyEventSink=tip.cast()?;
        let test=|vk| unsafe{keys.OnTestKeyDown(ctx,WPARAM(vk),Default::default())};
        let send=|vk| unsafe{keys.OnKeyDown(ctx,WPARAM(vk),Default::default())};
        assert!(!test(0x61)?.as_bool() && !send(0x61)?.as_bool());
        assert!(send(0x49)?.as_bool()); // I starts a code with more than one page.
        let id=events.id.get().expect("candidate page should be published");
        let first=unsafe{ui.GetUIElement(id)?.cast::<ITfCandidateListUIElement>()?.GetString(0)?};
        assert!(send(0x22)?.as_bool());
        let id=events.id.get().expect("second candidate page should be published");
        let page=unsafe{ui.GetUIElement(id)?.cast::<ITfCandidateListUIElement>()?};
        assert_eq!(unsafe{page.GetCurrentPage()?},1);
        let expected=unsafe{page.GetString(page.GetSelection()?)?};
        assert_ne!(first,expected);
        assert!(test(0x61)?.as_bool(),"NumPad 1 must be claimed when candidate 1 is available");
        assert!(send(0x61)?.as_bool());
        assert_eq!(String::from_utf16(&text.borrow()).unwrap(),expected.to_string());
        assert!(!test(0x61)?.as_bool() && !send(0x61)?.as_bool());
        unsafe{tip.Deactivate()?;source.UnadviseSink(cookie)?};
        Ok(())
    })
}

#[test]
fn uiless_host_receives_candidates_and_end_notifications() -> Result<()> {
    run_in_thread(IS_SEARCH, false, TF_TMAE_UIELEMENTENABLEDONLY, |manager, ctx, tid, text| {
        let ui: ITfUIElementMgr = manager.cast()?;
        let source: ITfSource = manager.cast()?;
        let events = Rc::new(CandidateEvents::default());
        let sink: ITfUIElementSink = CandidateSink { manager: ui.clone(), events: events.clone() }.into();
        let tip: ITfTextInputProcessor = crate::service::TextService::attach_private_test_store(manager, tid, TF_TMF_UIELEMENTENABLEDONLY)?.into();
        let keys: ITfKeyEventSink = tip.cast()?;
        unsafe {
            let cookie = source.AdviseSink(&ITfUIElementSink::IID, &sink)?;
            for key in b"IKUI" {
                let vk = windows::Win32::Foundation::WPARAM(*key as usize);
                assert!(keys.OnKeyDown(ctx, vk, Default::default())?.as_bool());
            }
            assert_eq!(events.opened.get(), 1);
            assert_eq!(events.candidates.borrow().first().map(String::as_str), Some("中"));
            let id = events.id.get().unwrap();
            assert!(keys.OnKeyDown(ctx, windows::Win32::Foundation::WPARAM(0x1b), Default::default())?.as_bool());
            assert!(text.borrow().is_empty());
            assert_eq!(events.closed.get(), 1);
            assert!(ui.GetUIElement(id).is_err());
            for key in b"IKUI" {
                let vk = windows::Win32::Foundation::WPARAM(*key as usize);
                assert!(keys.OnKeyDown(ctx, vk, Default::default())?.as_bool());
            }
            let element = ui.GetUIElement(events.id.get().unwrap())?;
            let integratable: ITfIntegratableCandidateListUIElement = element.cast()?;
            integratable.SetIntegrationStyle(GUID_INTEGRATIONSTYLE_SEARCHBOX)?;
            assert!(integratable.ShowCandidateNumbers()?.as_bool());
            let behavior: ITfCandidateListUIElementBehavior = element.cast()?;
            behavior.SetSelection(0)?;
            behavior.Finalize()?;
            assert_eq!(String::from_utf16(&text.borrow()).unwrap(), "中");
            assert_eq!(events.opened.get(), 2);
            assert_eq!(events.closed.get(), 2);
            assert!(behavior.Finalize().is_err(), "stale UI cannot commit again");
            tip.Deactivate()?;
            source.UnadviseSink(cookie)?;
        }
        Ok(())
    })
}

#[test]
fn uiless_key_sink_refuses_sensitive_or_readonly_contexts() -> Result<()> {
    for (scope, readonly, flags) in [
        (IS_PASSWORD, false, TF_TMF_UIELEMENTENABLEDONLY),
        (IS_PRIVATE, false, TF_TMF_IMMERSIVEMODE),
        (IS_SEARCH, true, TF_TMF_UIELEMENTENABLEDONLY),
        (IS_SEARCH, false, TF_TMF_UIELEMENTENABLEDONLY | TF_TMF_SECUREMODE),
    ] {
        run_in_thread(scope, readonly, TF_TMAE_UIELEMENTENABLEDONLY, |manager, ctx, tid, text| {
            let tip: ITfTextInputProcessor = crate::service::TextService::attach_private_test_store(manager, tid, flags)?.into();
            let keys: ITfKeyEventSink = tip.cast()?;
            unsafe {
                let vk = windows::Win32::Foundation::WPARAM(b'I' as usize);
                assert!(!keys.OnTestKeyDown(ctx, vk, Default::default())?.as_bool());
                assert!(!keys.OnKeyDown(ctx, vk, Default::default())?.as_bool());
                assert!(text.borrow().is_empty());
                tip.Deactivate()?;
            }
            Ok(())
        })?;
    }
    Ok(())
}

#[test]
fn search_function_converts_only_recognized_stroke_queries() -> Result<()> {
    run_in_thread(IS_SEARCH, false, TF_TMAE_UIELEMENTENABLEDONLY, |manager, _, tid, _| {
        let tip: ITfTextInputProcessor = crate::service::TextService::attach_private_test_store(manager, tid, TF_TMF_UIELEMENTENABLEDONLY)?.into();
        let provider: ITfFunctionProvider = tip.cast().expect("search must discover the registered function interface");
        unsafe {
            assert_eq!(provider.GetType()?, crate::CLSID_HK_STROKE);
            let conversion: ITfFnSearchCandidateProvider = provider.GetFunction(&GUID::zeroed(), &ITfFnSearchCandidateProvider::IID)?.cast()?;
            let app = BSTR::new();
            let candidates = conversion.GetSearchCandidates(&BSTR::from("丨乛一丨"), &app)?;
            assert_eq!(candidates.GetCandidate(0)?.GetString()?.to_string(), "中");
            let iterator = candidates.EnumCandidates()?;
            let mut entry = [None];
            let mut fetched = 0;
            iterator.Next(&mut entry, &mut fetched)?;
            assert_eq!(fetched, 1);
            assert_eq!(entry[0].as_ref().unwrap().GetString()?.to_string(), "中");
            let empty = conversion.GetSearchCandidates(&BSTR::from("https://example.invalid/"), &app)?;
            assert_eq!(empty.GetCandidateNum()?, 0);
            tip.Deactivate()?;
        }
        Ok(())
    })
}