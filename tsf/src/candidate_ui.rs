//! TSF-owned candidate UI. The editor can render the list without a KongStroke window.
use crate::{ModuleLease, service::Input, state::{PAGE_SIZE, Preview}};
use std::{cell::{Cell, RefCell}, rc::{Rc, Weak}};
use windows::Win32::{Foundation::{E_INVALIDARG, E_NOTIMPL, E_POINTER, E_UNEXPECTED, HWND, LPARAM, RECT, WPARAM}, UI::TextServices::*};
use windows::core::{BOOL, BSTR, GUID, Result, implement};

const CANDIDATE_GUID: GUID = GUID::from_u128(0xa625d327_b8ae_4f28_b80c_ed4499a08e92);
const UPDATES: u32 = TF_CLUIE_DOCUMENTMGR | TF_CLUIE_COUNT | TF_CLUIE_SELECTION | TF_CLUIE_STRING | TF_CLUIE_PAGEINDEX | TF_CLUIE_CURRENTPAGE;
type Anchor = (HWND, RECT);

pub(crate) struct Snapshot {
    pub matches: Vec<char>,
    pub preview: Preview,
    pub anchor: Option<Anchor>,
}

struct List {
    input: Weak<Input>,
    doc: ITfDocumentMgr,
    tid: u32,
    data: RefCell<Snapshot>,
    pages: RefCell<Vec<u32>>,
    selected: Cell<u32>,
    live: Cell<bool>,
    show: Cell<bool>,
    shown: Cell<bool>,
    integrated: Cell<bool>,
    allow_window: bool,
    requires_draft: bool,
}

impl List {
    fn replace(&self, data: Snapshot) {
        self.selected.set(((data.preview.page - 1) * PAGE_SIZE) as u32);
        *self.pages.borrow_mut() = (0..data.matches.len()).step_by(PAGE_SIZE).map(|i| i as u32).collect();
        *self.data.borrow_mut() = data;
    }

    fn draw(&self) {
        let Some(input) = self.input.upgrade() else { return; };
        if !self.live.get() || !self.allow_window { return; }
        let data = self.data.borrow();
        let preview = data.preview.clone();
        let anchor = data.anchor;
        drop(data);
        self.shown.set(false);
        if self.show.get() && !self.integrated.get() {
            if let Some((owner, rect)) = anchor {
                if input.popup.show(owner, rect, &preview).is_ok() { self.shown.set(true); return; }
            }
        }
        input.popup.close();
    }
}

#[implement(ITfCandidateListUIElementBehavior, ITfIntegratableCandidateListUIElement)]
struct Element { _lease: ModuleLease, list: Rc<List> }

impl ITfUIElement_Impl for Element_Impl {
    fn GetDescription(&self) -> Result<BSTR> { Ok(BSTR::from("港筆候選字")) }
    fn GetGUID(&self) -> Result<GUID> { Ok(CANDIDATE_GUID) }
    fn Show(&self, show: BOOL) -> Result<()> { self.list.show.set(show.as_bool()); self.list.draw(); Ok(()) }
    fn IsShown(&self) -> Result<BOOL> { Ok(self.list.shown.get().into()) }
}

impl ITfCandidateListUIElement_Impl for Element_Impl {
    fn GetUpdatedFlags(&self) -> Result<u32> { Ok(UPDATES) }
    fn GetDocumentMgr(&self) -> Result<ITfDocumentMgr> { Ok(self.list.doc.clone()) }
    fn GetCount(&self) -> Result<u32> { Ok(self.list.data.borrow().matches.len() as u32) }
    fn GetSelection(&self) -> Result<u32> { Ok(self.list.selected.get()) }
    fn GetString(&self, i: u32) -> Result<BSTR> {
        let ch = *self.list.data.borrow().matches.get(i as usize).ok_or(E_INVALIDARG)?;
        let mut buf = [0u16; 2];
        Ok(BSTR::from_wide(ch.encode_utf16(&mut buf)))
    }
    fn GetPageIndex(&self, indices: *mut u32, size: u32, count: *mut u32) -> Result<()> {
        if count.is_null() { return Err(E_POINTER.into()); }
        let pages = self.list.pages.borrow();
        unsafe { count.write(pages.len() as u32); }
        if !indices.is_null() {
            if (size as usize) < pages.len() { return Err(E_INVALIDARG.into()); }
            unsafe { std::ptr::copy_nonoverlapping(pages.as_ptr(), indices, pages.len()); }
        }
        Ok(())
    }
    fn SetPageIndex(&self, indices: *const u32, count: u32) -> Result<()> {
        let n = self.list.data.borrow().matches.len();
        // Desktop keeps its fixed layout; host rendering may split pages differently.
        if count == 0 || count as usize > n || indices.is_null() { return Err(E_INVALIDARG.into()); }
        let pages = unsafe { std::slice::from_raw_parts(indices, count as usize) };
        if pages[0] != 0 || pages.iter().any(|i| *i as usize >= n) || pages.windows(2).any(|p| p[0] >= p[1]) {
            return Err(E_INVALIDARG.into());
        }
        *self.list.pages.borrow_mut() = pages.to_vec();
        Ok(())
    }
    fn GetCurrentPage(&self) -> Result<u32> {
        let selected = self.list.selected.get();
        Ok(self.list.pages.borrow().partition_point(|i| *i <= selected).saturating_sub(1) as u32)
    }
}

impl ITfCandidateListUIElementBehavior_Impl for Element_Impl {
    fn SetSelection(&self, i: u32) -> Result<()> {
        if !self.list.live.get() { return Err(E_UNEXPECTED.into()); }
        if i >= self.GetCount()? { return Err(E_INVALIDARG.into()); }
        self.list.selected.set(i);
        Ok(())
    }
    fn Finalize(&self) -> Result<()> {
        if !self.list.live.get() { return Err(E_UNEXPECTED.into()); }
        let ch = *self.list.data.borrow().matches.get(self.list.selected.get() as usize).ok_or(E_INVALIDARG)?;
        self.list.input.upgrade().ok_or(E_UNEXPECTED)?.pick_from_ui(self.list.tid, ch, self.list.requires_draft || self.list.integrated.get())
    }
    fn Abort(&self) -> Result<()> {
        if !self.list.live.get() { return Err(E_UNEXPECTED.into()); }
        self.list.input.upgrade().ok_or(E_UNEXPECTED)?.reset(false);
        Ok(())
    }
}

impl ITfIntegratableCandidateListUIElement_Impl for Element_Impl {
    fn SetIntegrationStyle(&self, style: &GUID) -> Result<()> {
        if *style != GUID_INTEGRATIONSTYLE_SEARCHBOX { return Err(E_NOTIMPL.into()); }
        self.list.integrated.set(true);
        self.list.draw();
        Ok(())
    }
    fn GetSelectionStyle(&self) -> Result<TfIntegratableCandidateListSelectionStyle> { Ok(STYLE_ACTIVE_SELECTION) }
    fn OnKeyDown(&self, key: WPARAM, _: LPARAM) -> Result<BOOL> {
        if !self.list.live.get() { return Ok(false.into()); }
        // Only handle explicit host navigation actions here; ordinary key input
        // belongs to the service keystroke sink. Do not submit raw stroke glyphs.
        match key.0 {
            0x0d => { self.Finalize()?; Ok(true.into()) }
            0x1b => { self.Abort()?; Ok(true.into()) }
            _ => Ok(false.into()),
        }
    }
    fn ShowCandidateNumbers(&self) -> Result<BOOL> { Ok(true.into()) }
    fn FinalizeExactCompositionString(&self) -> Result<()> { Err(E_NOTIMPL.into()) }
}

#[derive(Clone)]
struct Published { mgr: ITfUIElementMgr, id: u32, list: Rc<List> }
impl Published {
    fn end(self) {
        self.list.live.set(false);
        self.list.shown.set(false);
        let _ = unsafe { self.mgr.EndUIElement(self.id) };
    }
}

#[derive(Default)]
pub(crate) struct CandidateUi { open: RefCell<Option<Published>>, generation: Cell<u64> }

impl CandidateUi {
    pub(crate) fn clear(&self) {
        self.generation.set(self.generation.get().wrapping_add(1));
        let open = self.open.borrow_mut().take();
        if let Some(open) = open { open.end(); }
    }

    pub(crate) fn publish(&self, mgr: &ITfUIElementMgr, input: &Rc<Input>, ctx: &ITfContext, tid: u32, allow_window: bool, requires_draft: bool, data: Snapshot) -> Result<()> {
        let open = self.open.borrow().clone();
        let current = if let Some(open) = open {
            open.list.replace(data);
            open
        } else {
            let generation = self.generation.get();
            let doc = unsafe { ctx.GetDocumentMgr()? };
            let list = Rc::new(List {
                input: Rc::downgrade(input), doc, tid, allow_window, requires_draft,
                data: RefCell::new(data), pages: RefCell::default(), selected: Cell::default(),
                live: Cell::default(), show: Cell::default(), shown: Cell::default(), integrated: Cell::default(),
            });
            let data = list.data.borrow();
            let pages = (0..data.matches.len()).step_by(PAGE_SIZE).map(|i| i as u32).collect();
            list.selected.set(((data.preview.page - 1) * PAGE_SIZE) as u32);
            drop(data);
            *list.pages.borrow_mut() = pages;
            let element: ITfCandidateListUIElementBehavior = Element { _lease: ModuleLease::new(), list: list.clone() }.into();
            let mut show = BOOL::from(allow_window);
            let mut id = 0;
            unsafe { mgr.BeginUIElement(&element, &mut show, &mut id)?; }
            let published = Published { mgr: mgr.clone(), id, list };
            if self.generation.get() != generation {
                published.end();
                return Err(E_UNEXPECTED.into());
            }
            published.list.show.set(show.as_bool());
            published.list.live.set(true);
            *self.open.borrow_mut() = Some(published.clone());
            published
        };
        current.list.draw();
        // In particular, notify after Begin when the editor took over rendering.
        unsafe { current.mgr.UpdateUIElement(current.id) }
    }
}

impl Drop for CandidateUi {
    fn drop(&mut self) { self.clear(); }
}
