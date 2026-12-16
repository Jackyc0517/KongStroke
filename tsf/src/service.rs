use crate::{ModuleLease, candidate_ui::{CandidateUi, Snapshot}, draft::Draft, popup::Popup, state::{Key, State, interpret}};
use crate::input_mode::{self, Options, Punctuation, Shift, Shortcut, Tap};
use crate::{learning::Learner,mode_button};
use crate::popup::mode_hint::ModeHint;
use crate::{preferences::read_mode_shortcut, search_shortcut::{self, SearchShortcut}, shortcut_policy, shortcut_wire::SHARED_MODE};
use std::{cell::{Cell, RefCell}, collections::HashMap, mem::ManuallyDrop, ptr::null_mut, rc::Rc};
use windows::Win32::Foundation::{E_ACCESSDENIED, E_FAIL, E_NOINTERFACE, E_POINTER, E_UNEXPECTED, HWND, LPARAM, RECT, WPARAM};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Variant::{VARIANT, VT_BOOL, VT_EMPTY, VT_I4, VT_NULL, VT_UNKNOWN, VariantClear};
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT};
use windows::Win32::UI::TextServices::*;
use windows::core::{BOOL, BSTR, GUID, IUnknown, IUnknownImpl, Interface, Ref, Result, implement};

#[derive(Clone, Copy, PartialEq, Eq)]
enum UiMode { Desktop, Immersive, Host, Disabled }

impl UiMode {
    fn from_flags(flags: u32) -> Self {
        if flags & TF_TMF_SECUREMODE != 0 { Self::Disabled }
        else if flags & TF_TMF_UIELEMENTENABLEDONLY != 0 { Self::Host }
        else if flags & TF_TMF_IMMERSIVEMODE != 0 { Self::Immersive }
        else { Self::Desktop }
    }
    fn native_ui(self) -> bool { matches!(self, Self::Desktop | Self::Immersive) }
    fn requires_draft(self) -> bool { matches!(self, Self::Host | Self::Immersive) }
}

struct Active {
    tid: u32,
    manager: ITfThreadMgr,
    sinks: Option<Sinks>,
    ui_mode: UiMode,
    ui: ITfUIElementMgr,
    search_shortcut: Option<SearchShortcut>,
}

struct Sinks {
    keys: ITfKeystrokeMgr,
    source: ITfSource,
    focus_cookie: u32,
    functions: Option<ITfSourceSingle>,
    mode_button: Option<mode_button::Registration>,
}

pub(crate) struct ModeOrigin<'a> {
    pub manager: &'a ITfThreadMgr,
    pub tid: u32,
    pub expected_context: Option<&'a ITfContext>,
}

#[implement(ITfTextInputProcessor, ITfTextInputProcessorEx, ITfKeyEventSink, ITfThreadMgrEventSink, ITfFunctionProvider)]
pub struct TextService {
    _lease: ModuleLease,
    active: RefCell<Option<Active>>,
    input: Rc<Input>,
}

#[derive(Default)]
pub(crate) struct Input {
    pending_context: RefCell<Option<ITfContext>>,
    state: RefCell<State>,
    learner: Cell<Learner>,
    rank_counts: RefCell<Option<HashMap<char,u32>>>,
    draft: Draft,
    pub(crate) popup: Popup,
    mode_hint: ModeHint,
    candidates: CandidateUi,
    english: Cell<bool>,
    tap: RefCell<Tap>,
    double_quote: Cell<bool>,
    single_quote: Cell<bool>,
    pub(crate) mode_updates: mode_button::Updates,
    #[cfg(test)]
    options: Cell<Option<Options>>,
    #[cfg(test)]
    registry_shortcut: Cell<Option<std::result::Result<u32, i32>>>,
}

impl TextService {
    pub fn new() -> Self {
        Self {
            _lease: ModuleLease::new(),
            active: RefCell::default(),
            input: Rc::default(),
        }
    }

    // The private host supplies native TSF edit/UI services but deliberately has
    // no registered TIP. Its keys are delivered directly to the same sink.
    #[cfg(test)]
    pub(crate) fn attach_private_test_store(manager: &ITfThreadMgr, tid: u32, flags: u32) -> Result<Self> {
        let mut tip = Self::new();
        *tip.active.get_mut() = Some(Active { tid, manager: manager.clone(), sinks: None, ui_mode: UiMode::from_flags(flags), ui: manager.cast()?, search_shortcut: None });
        Ok(tip)
    }
    #[cfg(test)]
    pub(crate) fn set_test_input_options(&self,flipped:bool,shortcut:u32) {
        self.input.options.set(Some(Options { flipped }));
        self.input.registry_shortcut.set(Some(Ok(shortcut)));
    }
    #[cfg(test)]
    pub(crate) fn set_test_shortcut_source(&self, manager: &ITfThreadMgr, id: GUID, search: bool, registry: std::result::Result<u32, i32>) {
        self.input.options.set(Some(Options { flipped: false }));
        self.input.registry_shortcut.set(Some(registry));
        let mut active = self.active.borrow_mut();
        let active = active.as_mut().expect("attached private TSF store");
        active.search_shortcut = SearchShortcut::attach(manager, id, search, active.ui_mode == UiMode::Disabled);
    }
    #[cfg(test)]
    pub(crate) fn private_test_input(&self) -> Rc<Input> { self.input.clone() }
    #[cfg(test)]
    pub(crate) fn set_test_learner(&self,learner:Learner) {self.input.learner.set(learner);}
    #[cfg(test)]
    pub(crate) fn private_test_has_shortcut_source(&self) -> bool {
        self.active.borrow().as_ref().is_some_and(|active| active.search_shortcut.is_some())
    }
}

impl Input {
    #[cfg(test)]
    pub(crate) fn set_test_shortcut(&self,shortcut:u32) { self.registry_shortcut.set(Some(Ok(shortcut))); }
    #[cfg(test)]
    pub(crate) fn private_test_matches(&self)->Vec<char> {self.state.borrow().matches().to_vec()}

    fn options(&self)->Options {
        #[cfg(test)]
        if let Some(options)=self.options.get(){return options;}
        Options::configured()
    }
    pub(crate) fn english(&self)->bool {self.english.get()}
    pub(crate) fn switch_mode(&self, origin: Option<ModeOrigin<'_>>) {
        let generation=self.mode_hint.close();
        self.reset(false);
        *self.tap.borrow_mut()=Tap::default();
        self.double_quote.set(false);self.single_quote.set(false);
        self.english.set(!self.english());
        let english=self.english();
        self.mode_updates.mode_changed();
        if let Some(ModeOrigin {manager,tid,expected_context})=origin {
            // A language-bar click has no context of its own. Never use a cached
            // candidate location, shell click coordinates, or a foreground guess.
            let _=(|| -> Option<()> {
                let focused=|| unsafe { manager.GetFocus().ok()?.GetTop().ok() };
                let ctx=focused()?;
                if expected_context.is_some_and(|expected| *expected!=ctx) { return None; }
                let anchor=check_context_policy(&ctx,tid,Locate::Caret,false,false)??;
                let ui=manager.cast::<ITfUIElementMgr>().ok()?;
                if focused().as_ref()!=Some(&ctx) { return None; }
                self.mode_hint.show(generation,&self.popup,&ui,anchor,english).ok()
            })();
        }
    }
    fn punctuate(&self,ctx:&ITfContext,tid:u32,value:Punctuation)->Result<()> {
        let ch=value.output(self.double_quote.get(),self.single_quote.get());
        let current=self.state.borrow().selected(0);
        let text:String=current.into_iter().chain([ch]).collect();
        let policy=self.write_learning(false);
        let result=if self.draft.active(){self.draft.finish_confirmed(ctx,tid,&text,policy)}else{commit_text(ctx,tid,text,true,policy)};
        if self.pending_context.borrow().is_some(){self.reset(result.is_ok());}
        result?;
        match value {Punctuation::DoubleQuote=>self.double_quote.set(!self.double_quote.get()),Punctuation::SingleQuote=>self.single_quote.set(!self.single_quote.get()),_=>{}}
        Ok(())
    }
    pub(crate) fn reset(&self, animate: bool) {
        self.state.borrow_mut().clear();
        self.rank_counts.borrow_mut().take();
        self.pending_context.borrow_mut().take();
        self.candidates.clear();
        if animate {self.popup.dismiss();}else{self.popup.close();}
        self.draft.cancel();
    }

    fn can_keep_personal_order(&self,ctx:&ITfContext,tid:u32)->bool {
        !self.has_personal_order() || self.learner.get().enabled() && learning_allowed(ctx,tid)
    }

    fn has_personal_order(&self)->bool {
        self.rank_counts.borrow().as_ref().is_some_and(|counts| !counts.is_empty())
    }

    fn write_learning(&self,verify:bool)->WriteLearning {
        let learner=self.learner.get();
        if self.has_personal_order(){WriteLearning::Require(learner)}
        else if verify {WriteLearning::Verify(learner)}
        else {WriteLearning::Ignore}
    }

    fn pick(&self, ctx: &ITfContext, tid: u32, ch: char) -> Result<()> {
        let pattern=self.state.borrow().pattern().to_owned();
        let text=ch.to_string();
        let policy=self.write_learning(true);
        let result=if self.draft.active() {
            self.draft.finish_confirmed(ctx,tid,&text,policy)
        }else{commit_text(ctx,tid,text,false,policy)};
        self.reset(result.is_ok());
        if result? {self.learner.get().record_confirmed(&pattern,ch,false);}
        Ok(())
    }

    pub(crate) fn pick_from_ui(&self, tid: u32, ch: char, requires_draft: bool) -> Result<()> {
        let ctx = self.pending_context.borrow().clone().ok_or(E_UNEXPECTED)?;
        if requires_draft && !self.draft.active() { self.reset(false); return Err(E_UNEXPECTED.into()); }
        self.pick(&ctx, tid, ch)
    }
}

impl TextService_Impl {
    fn clear(&self) { self.input.reset(false); *self.input.tap.borrow_mut()=Tap::default(); }
    fn clear_context_ui(&self) { self.input.mode_hint.close(); self.clear(); }
    fn focus_changed(&self) {self.clear_context_ui();self.input.double_quote.set(false);self.input.single_quote.set(false);}

    fn shortcut(&self) -> Shortcut {
        let registry = read_mode_shortcut;
        #[cfg(test)]
        let registry = || self.input.registry_shortcut.get().unwrap_or_else(registry);
        Shortcut::saved(shortcut_policy::effective(registry(), || {
            let source = self.active.borrow().as_ref()?.search_shortcut.clone()?;
            source.read()
        }))
    }

    fn shift_released(&self,ctx:Option<&ITfContext>,key:WPARAM,flags:LPARAM) {
        let Some(side)=Shift::of(key.0,flags.0) else{return;};
        let choice = self.shortcut();
        let tap=self.input.tap.borrow_mut().release(side,choice);
        if tap && !shortcut_modifier_down() && let Some(ctx)=ctx && self.editable_tid(ctx,false).is_some(){self.switch_keyboard_mode(ctx);}
    }

    fn switch_keyboard_mode(&self,ctx:&ITfContext) {
        let native=self.active.borrow().as_ref().filter(|a|a.ui_mode.native_ui()).map(|a|(a.manager.clone(),a.tid));
        self.input.switch_mode(native.as_ref().map(|(manager,tid)|ModeOrigin {manager,tid:*tid,expected_context:Some(ctx)}));
    }

    fn editable_tid(&self,ctx:&ITfContext,punctuation:bool)->Option<u32> {
        let tid=self.active.borrow().as_ref().and_then(|a|(a.ui_mode!=UiMode::Disabled).then_some(a.tid))?;
        if self.input.pending_context.borrow().as_ref().is_some_and(|pending| pending!=ctx){return None;}
        check_context_kind(ctx,tid,false,punctuation)?;
        Some(tid)
    }
    fn punctuation_key(&self,ctx:&ITfContext,key:usize)->Option<(u32,Punctuation)> {
        if self.input.english() || shortcut_modifier_down(){return None;}
        let kind=input_mode::punctuation(key)?;
        if self.input.draft.active() && self.input.state.borrow().selected(0).is_none(){return None;}
        Some((self.editable_tid(ctx,true)?,kind))
    }

    fn context_key(&self, ctx: &ITfContext, wparam: WPARAM) -> Option<(u32, Key, UiMode, Option<(HWND, RECT)>)> {
        if self.input.english() || shortcut_modifier_down() || input_mode::down(VK_SHIFT) { return None; }
        let (tid, ui_mode) = self.active.borrow().as_ref().map(|a| (a.tid, a.ui_mode))?;
        if ui_mode == UiMode::Disabled { return None; }
        let key = interpret(self.input.options().remap(wparam.0))?;
        if self.input.pending_context.borrow().as_ref().is_some_and(|pending| pending != ctx) {
            return None;
        }
        if !self.input.state.borrow().accepts(key) { return None; }
        let desktop = ui_mode == UiMode::Desktop;
        let anchor = check_context(ctx, tid, ui_mode.native_ui())?;
        if desktop && anchor.is_none() && self.input.pending_context.borrow().is_none() { return None; }
        Some((tid, key, ui_mode, anchor))
    }

    fn activate(&self, manager: &ITfThreadMgr, tid: u32, ui_mode: UiMode) -> Result<()> {
        if self.active.borrow().is_some() { return Err(E_UNEXPECTED.into()); }
        let keys: ITfKeystrokeMgr = manager.cast()?;
        let source: ITfSource = manager.cast()?;
        let ui: ITfUIElementMgr = manager.cast()?;
        let focus_sink: ITfThreadMgrEventSink = self.to_interface();
        let key_sink: ITfKeyEventSink = self.to_interface();
        let focus_cookie = unsafe { source.AdviseSink(&ITfThreadMgrEventSink::IID, &focus_sink) }
            .map_err(|err| windows::core::Error::new(err.code(), "ITfSource::AdviseSink(thread focus)"))?;
        if let Err(err) = unsafe { keys.AdviseKeyEventSink(tid, &key_sink, true) } {
            let _ = unsafe { source.UnadviseSink(focus_cookie) };
            return Err(windows::core::Error::new(err.code(), "ITfKeystrokeMgr::AdviseKeyEventSink"));
        }
        let functions = if ui_mode != UiMode::Disabled {
            let provider: ITfFunctionProvider = self.to_interface();
            let registered = manager.cast::<ITfSourceSingle>().and_then(|single| {
                unsafe { single.AdviseSingleSink(tid, &ITfFunctionProvider::IID, &provider)?; }
                Ok(single)
            });
            match registered {
                Ok(single) => Some(single),
                Err(err) if ui_mode == UiMode::Host => {
                    let _ = unsafe { keys.UnadviseKeyEventSink(tid) };
                    let _ = unsafe { source.UnadviseSink(focus_cookie) };
                    return Err(windows::core::Error::new(err.code(), "ITfSourceSingle::AdviseSingleSink(search)"));
                }
                Err(_) => None, // Do not break ordinary desktop typing on hosts without the search contract.
            }
        } else { None };
        let mode_button=ui_mode.native_ui().then(||mode_button::Registration::add(manager,tid,&self.input).ok()).flatten();
        let secure = ui_mode == UiMode::Disabled;
        let search_shortcut = SearchShortcut::attach(manager, SHARED_MODE, !secure && search_shortcut::is_search_host(), secure);
        *self.active.borrow_mut() = Some(Active { tid, manager: manager.clone(), sinks: Some(Sinks { keys, source, focus_cookie, functions, mode_button }), ui_mode, ui, search_shortcut });
        Ok(())
    }
}

impl ITfTextInputProcessorEx_Impl for TextService_Impl {
    fn ActivateEx(&self, manager: Ref<ITfThreadMgr>, tid: u32, flags: u32) -> Result<()> {
        self.activate(manager.as_ref().ok_or(E_POINTER)?, tid, UiMode::from_flags(flags))
    }
}

impl ITfTextInputProcessor_Impl for TextService_Impl {
    fn Activate(&self, manager: Ref<ITfThreadMgr>, tid: u32) -> Result<()> {
        let manager = manager.as_ref().ok_or(E_POINTER)?;
        let mode = manager.cast::<ITfThreadMgrEx>().ok()
            .and_then(|ex| unsafe { ex.GetActiveFlags() }.ok())
            .map_or(UiMode::Disabled, UiMode::from_flags);
        self.activate(manager, tid, mode)
    }

    fn Deactivate(&self) -> Result<()> {
        let mut active = self.active.borrow_mut().take();
        if let Some(sinks)=active.as_mut().and_then(|active|active.sinks.as_mut()) { drop(sinks.mode_button.take()); }
        self.clear_context_ui();
        if let Some(active) = active {
            if let Some(sinks) = active.sinks {
                self.input.mode_updates.disconnect();
                let keys = unsafe { sinks.keys.UnadviseKeyEventSink(active.tid) };
                let focus = unsafe { sinks.source.UnadviseSink(sinks.focus_cookie) };
                let functions = sinks.functions.map_or(Ok(()), |source| unsafe {
                    source.UnadviseSingleSink(active.tid, &ITfFunctionProvider::IID)
                });
                keys.and(focus).and(functions)?;
            }
        }
        Ok(())
    }
}

impl ITfFunctionProvider_Impl for TextService_Impl {
    fn GetType(&self) -> Result<GUID> { Ok(crate::CLSID_HK_STROKE) }
    fn GetDescription(&self) -> Result<BSTR> { Ok(BSTR::from("港筆")) }
    fn GetFunction(&self, guid: *const GUID, iid: *const GUID) -> Result<IUnknown> {
        if guid.is_null() || iid.is_null() { return Err(E_POINTER.into()); }
        if unsafe { *guid != GUID::zeroed() || *iid != ITfFnSearchCandidateProvider::IID } {
            return Err(E_NOINTERFACE.into());
        }
        if !self.active.borrow().as_ref().is_some_and(|a| a.ui_mode != UiMode::Disabled) {
            return Err(E_ACCESSDENIED.into());
        }
        Ok(crate::search::function().into())
    }
}

impl ITfThreadMgrEventSink_Impl for TextService_Impl {
    fn OnInitDocumentMgr(&self, _: Ref<ITfDocumentMgr>) -> Result<()> { Ok(()) }
    fn OnUninitDocumentMgr(&self, _: Ref<ITfDocumentMgr>) -> Result<()> { self.clear_context_ui(); Ok(()) }
    fn OnSetFocus(&self, _: Ref<ITfDocumentMgr>, _: Ref<ITfDocumentMgr>) -> Result<()> { self.focus_changed(); Ok(()) }
    fn OnPushContext(&self, _: Ref<ITfContext>) -> Result<()> { self.clear_context_ui(); Ok(()) }
    fn OnPopContext(&self, _: Ref<ITfContext>) -> Result<()> { self.clear_context_ui(); Ok(()) }
}

impl ITfKeyEventSink_Impl for TextService_Impl {
    fn OnSetFocus(&self, _: BOOL) -> Result<()> { self.focus_changed(); Ok(()) }
    fn OnTestKeyDown(&self, ctx: Ref<ITfContext>, key: WPARAM, flags: LPARAM) -> Result<BOOL> {
        let side=Shift::of(key.0,flags.0);
        self.input.tap.borrow_mut().down(side,!shortcut_modifier_down(),input_mode::repeat(flags.0));
        if side.is_some(){return Ok(false.into());}
        if key.0 == 0xc0 && input_mode::alt_grave(key.0,self.shortcut()) {
            return Ok(ctx.as_ref().and_then(|c|self.editable_tid(c,false)).is_some().into());
        }
        // Unrelated keys get a chance to cancel the draft before returning to the app.
        let wants_cleanup = self.input.pending_context.borrow().is_some();
        Ok((wants_cleanup || ctx.as_ref().is_some_and(|ctx| self.punctuation_key(ctx,key.0).is_some() || self.context_key(ctx, key).is_some())).into())
    }
    fn OnTestKeyUp(&self, ctx: Ref<ITfContext>, key: WPARAM, flags: LPARAM) -> Result<BOOL> {
        self.shift_released(ctx.as_ref(),key,flags);
        Ok(false.into())
    }
    fn OnKeyDown(&self, ctx: Ref<ITfContext>, wparam: WPARAM, flags: LPARAM) -> Result<BOOL> {
        let Some(ctx) = ctx.as_ref() else { self.clear(); return Ok(false.into()); };
        let side=Shift::of(wparam.0,flags.0);
        self.input.tap.borrow_mut().down(side,!shortcut_modifier_down(),input_mode::repeat(flags.0));
        if side.is_some(){return Ok(false.into());}
        if wparam.0 == 0xc0 && input_mode::alt_grave(wparam.0,self.shortcut()) && self.editable_tid(ctx,false).is_some() {
            if !input_mode::repeat(flags.0){self.switch_keyboard_mode(ctx);}
            return Ok(true.into());
        }
        if let Some((tid,kind))=self.punctuation_key(ctx,wparam.0){return Ok(self.input.punctuate(ctx,tid,kind).is_ok().into());}
        let Some((tid, key, ui_mode, anchor)) = self.context_key(ctx, wparam) else {
            self.clear();
            return Ok(false.into());
        };
        if let Key::Pick(index) = key {
            let chosen = self.input.state.borrow().selected(index);
            let Some(ch) = chosen else { return Ok(false.into()); };
            if ui_mode.requires_draft() && !self.input.draft.active() {
                self.clear();
                return Ok(false.into());
            }
            return Ok(self.input.pick(ctx, tid, ch).is_ok().into());
        }
        *self.input.pending_context.borrow_mut() = Some(ctx.clone());
        let learner=self.input.learner.get();
        let rerank=matches!(key,Key::Stroke(_)|Key::Backspace);
        let use_counts=rerank && learner.enabled() && learning_allowed(ctx,tid);
        {
            let mut counts=self.input.rank_counts.borrow_mut();
            if rerank && !use_counts {counts.take();}
            let mut state=self.input.state.borrow_mut();
            state.apply_with_usage(key,|ch|if use_counts{
                counts.get_or_insert_with(||learner.snapshot()).get(&ch).copied().unwrap_or(0)
            }else{0});
            if state.pattern().is_empty(){counts.take();}
        }
        let preview = self.input.state.borrow().preview();
        if let Some(preview) = preview {
            if !matches!(key,Key::PageUp|Key::PageDown) && self.input.draft.update(ctx,tid,&preview.strokes).is_err()
                && (self.input.draft.active() || ui_mode.requires_draft()) {
                self.clear();
                return Ok(false.into());
            }
            // Even paging can publish the old order. Check after a draft write,
            // since the editor can change its scope while processing that write.
            if !self.input.can_keep_personal_order(ctx,tid) {
                self.input.rank_counts.borrow_mut().take();
                self.input.state.borrow_mut().restore_dictionary_order();
            }
            // TSF callbacks may have reset this composition during either session.
            if self.input.pending_context.borrow().as_ref()!=Some(ctx){return Ok(false.into());}
            let Some(mut preview)=self.input.state.borrow().preview() else{return Ok(false.into());};
            // This rectangle was read before we wrote the stroke. Some editors still
            // report the old layout for the new composition until their next UI pass.
            if self.input.draft.active() { preview.strokes.clear(); }
            let matches = self.input.state.borrow().matches().to_vec();
            let ui = self.active.borrow().as_ref().map(|a| a.ui.clone());
            if ui_mode.requires_draft() && matches.is_empty() {
                self.input.candidates.clear();
            } else if let Some(ui) = ui {
                let native = ui_mode.native_ui();
                let anchor = anchor.or_else(|| native.then(|| self.input.popup.last_origin()).flatten());
                let data = Snapshot { matches, preview, anchor };
                if self.input.candidates.publish(&ui, &self.input, ctx, tid, native, ui_mode.requires_draft(), data).is_err() {
                    self.clear();
                    return Ok(false.into());
                }
            }
        } else { self.input.reset(matches!(key,Key::Cancel|Key::Backspace)); }
        Ok(true.into())
    }
    fn OnKeyUp(&self, ctx: Ref<ITfContext>, key: WPARAM, flags: LPARAM) -> Result<BOOL> {
        // Some hosts call KeyUp directly. A tap is consumed only once even
        // when both callbacks arrive; Shift itself still goes to the editor.
        self.shift_released(ctx.as_ref(),key,flags);
        Ok(false.into())
    }
    fn OnPreservedKey(&self, _: Ref<ITfContext>, _: *const GUID) -> Result<BOOL> { Ok(false.into()) }
}

fn shortcut_modifier_down() -> bool {
    [VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN].into_iter().any(input_mode::down)
}

struct Variant(VARIANT);
impl Drop for Variant {
    fn drop(&mut self) { let _ = unsafe { VariantClear(&mut self.0) }; }
}

pub(crate) fn keyboard_enabled(ctx: &ITfContext) -> Result<bool> {
    if unsafe { ctx.GetStatus()?.dwDynamicFlags } & (TF_SD_READONLY | TF_SD_LOADING) != 0 { return Ok(false); }
    let compartments: ITfCompartmentMgr = ctx.cast()?;
    for id in [&GUID_COMPARTMENT_KEYBOARD_DISABLED, &GUID_COMPARTMENT_EMPTYCONTEXT] {
        let value = Variant(unsafe { compartments.GetCompartment(id)?.GetValue()? });
        let data = unsafe { &value.0.Anonymous.Anonymous };
        let disabled = match data.vt {
            VT_EMPTY | VT_NULL => false,
            VT_I4 => unsafe { data.Anonymous.lVal != 0 },
            VT_BOOL => unsafe { data.Anonymous.boolVal.0 != 0 },
            _ => true,
        };
        if disabled { return Ok(false); }
    }
    Ok(true)
}

fn scope_sensitive(scope: InputScope) -> bool {
    matches!(scope, IS_PASSWORD | IS_NUMERIC_PASSWORD | IS_NUMERIC_PIN | IS_ALPHANUMERIC_PIN | IS_ALPHANUMERIC_PIN_SET | IS_PRIVATE)
}

pub(crate) fn selection_range(ctx: &ITfContext, ec: u32) -> Result<Option<ITfRange>> {
    let mut selection = [TF_SELECTION::default()];
    let mut count = 0;
    unsafe { ctx.GetSelection(ec, TF_DEFAULT_SELECTION, &mut selection, &mut count)?; }
    let range = unsafe { ManuallyDrop::take(&mut selection[0].range) };
    Ok(if count == 1 { range } else { None })
}

pub(crate) fn scope_allowed(ctx: &ITfContext, ec: u32) -> Result<bool> {
    scope_allowed_kind(ctx,ec,false)
}

fn scope_allowed_kind(ctx: &ITfContext, ec: u32, punctuation:bool) -> Result<bool> {
    scope_policy(ctx,ec,punctuation,false)
}

fn scope_policy(ctx:&ITfContext,ec:u32,punctuation:bool,learning:bool)->Result<bool>{
    let Some(range) = selection_range(ctx, ec)? else { return Ok(false); };
    let prop = unsafe { ctx.GetAppProperty(&GUID_PROP_INPUTSCOPE)? };
    let value = match read_scope_value(&prop, ec, &range) {
        Ok(value) => Variant(value),
        // Stock Windows Notepad's document can fail GUID_PROP_INPUTSCOPE with
        // E_FAIL despite having an editable selection. This is not a general
        // missing-scope signal. Require independent proof of the document HWND.
        Err(e) if !learning && e.code() == E_FAIL && crate::notepad::is_focused_body(ctx) => return keyboard_enabled(ctx),
        Err(e) => return Err(e),
    };
    let entry = unsafe { &value.0.Anonymous.Anonymous };
    if matches!(entry.vt, VT_EMPTY | VT_NULL) { return Ok(!learning); }
    if entry.vt != VT_UNKNOWN { return Ok(false); }
    let Some(unknown) = (unsafe { (&*entry.Anonymous.punkVal).as_ref() }) else { return Ok(false); };
    let scope: ITfInputScope = unknown.cast()?;
    let (mut entries, mut len) = (null_mut(), 0);
    unsafe { scope.GetInputScopes(&mut entries, &mut len)?; }
    if entries.is_null() { return Ok(!learning && len == 0); }
    let allowed=if len>64{false}else{
        let declared=unsafe{std::slice::from_raw_parts(entries,len as usize)};
        if learning { !declared.is_empty() && declared.iter().all(|s|matches!(*s,IS_DEFAULT|IS_SEARCH)) }
        else { !declared.iter().copied().any(|scope|scope_sensitive(scope) || punctuation && matches!(scope,IS_URL|IS_EMAIL_USERNAME|IS_EMAIL_SMTPEMAILADDRESS|IS_EMAILNAME_OR_ADDRESS|IS_NUMBER|IS_NUMBER_FULLWIDTH|IS_DIGITS|IS_TELEPHONE_FULLTELEPHONENUMBER)) }
    };
    unsafe { CoTaskMemFree(Some(entries.cast())); }
    Ok(allowed)
}

fn read_scope_value(prop: &ITfReadOnlyProperty, ec: u32, range: &ITfRange) -> Result<VARIANT> {
    #[cfg(test)]
    if let Some(error) = crate::test_host::NOTEPAD_CASE.get().0 { return Err(error.into()); }
    unsafe { prop.GetValue(ec, range) }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Locate { None, Candidate, Caret }

#[implement(ITfEditSession)]
struct CheckContext { _lease: ModuleLease, ctx: ITfContext, locate: Locate, punctuation:bool, learning:bool, result: Rc<Cell<Option<(HWND, RECT)>>> }

impl ITfEditSession_Impl for CheckContext_Impl {
    fn DoEditSession(&self, ec: u32) -> Result<()> {
        if !scope_policy(&self.ctx,ec,self.punctuation,self.learning)? { return Err(E_ACCESSDENIED.into()); }
        if self.locate==Locate::None { return Ok(()); }
        let Some(range) = selection_range(&self.ctx, ec)? else { return Ok(()); };
        if self.locate==Locate::Caret {
            if !unsafe { range.IsEmpty(ec)? }.as_bool() { return Ok(()); }
        } else { unsafe { range.Collapse(ec, TF_ANCHOR_START)?; } }
        let view = unsafe { self.ctx.GetActiveView()? };
        let mut rect = RECT::default();
        let mut clipped = BOOL(0);
        // An editor can withhold geometry during layout even when its TSF
        // context is still safe to edit. Keep the existing preedit in that case.
        if unsafe { view.GetTextExt(ec, &range, &mut rect, &mut clipped) }.is_err(){return Ok(());}
        let owner = unsafe { view.GetWnd()? };
        if !clipped.as_bool() && rect != RECT::default() && !owner.0.is_null() {
            self.result.set(Some((owner, rect)));
        }
        Ok(())
    }
}

fn check_context(ctx: &ITfContext, tid: u32, locate: bool) -> Option<Option<(HWND, RECT)>> {
    check_context_kind(ctx,tid,locate,false)
}

fn check_context_kind(ctx: &ITfContext, tid: u32, locate: bool, punctuation:bool) -> Option<Option<(HWND, RECT)>> {
    check_context_policy(ctx,tid,if locate {Locate::Candidate} else {Locate::None},punctuation,false)
}

pub(crate) fn learning_allowed(ctx:&ITfContext,tid:u32)->bool {
    check_context_policy(ctx,tid,Locate::None,false,true).is_some()
}

#[derive(Clone,Copy)]
pub(crate) enum WriteLearning { Ignore, Verify(Learner), Require(Learner) }
impl WriteLearning {
    pub(crate) fn check(self,ctx:&ITfContext,ec:u32)->Result<bool> {
        let learner=match self {Self::Ignore=>return Ok(false),Self::Verify(l)|Self::Require(l)=>l};
        let allowed=learner.enabled() && keyboard_enabled(ctx).unwrap_or(false)
            && scope_policy(ctx,ec,false,true).unwrap_or(false);
        // A personalized index cannot silently become the same index in a different order.
        if !allowed && matches!(self,Self::Require(_)){return Err(E_ACCESSDENIED.into());}
        Ok(allowed)
    }
}

fn check_context_policy(ctx:&ITfContext,tid:u32,locate:Locate,punctuation:bool,learning:bool)->Option<Option<(HWND,RECT)>>{
    if !keyboard_enabled(ctx).unwrap_or(false) { return None; }
    let result = Rc::new(Cell::new(None));
    let session: ITfEditSession = CheckContext { _lease: ModuleLease::new(), ctx: ctx.clone(), locate, punctuation,learning,result: result.clone() }.into();
    let hr = unsafe { ctx.RequestEditSession(tid, &session, TF_ES_SYNC | TF_ES_READ) }.ok()?;
    (hr == windows::Win32::Foundation::S_OK).then(|| result.get())
}

#[cfg(test)]
pub(crate) fn commit(ctx: &ITfContext, tid: u32, ch: char) -> Result<()> {
    commit_text(ctx,tid,ch.to_string(),false,WriteLearning::Ignore).map(drop)
}

fn commit_text(ctx: &ITfContext, tid: u32, text:String,punctuation:bool,policy:WriteLearning) -> Result<bool> {
    let receipt=Rc::new(Cell::new(None));
    let session: ITfEditSession = Commit { _lease: ModuleLease::new(), ctx: ctx.clone(), text,punctuation,policy,receipt:receipt.clone() }.into();
    unsafe { ctx.RequestEditSession(tid, &session, TF_ES_SYNC | TF_ES_READWRITE) }?.ok()?;
    receipt.get().ok_or_else(|| E_UNEXPECTED.into())
}

#[implement(ITfEditSession)]
struct Commit { _lease: ModuleLease, ctx: ITfContext, text:String,punctuation:bool,policy:WriteLearning,receipt:Rc<Cell<Option<bool>>> }
impl ITfEditSession_Impl for Commit_Impl {
    fn DoEditSession(&self, ec: u32) -> Result<()> {
        if !keyboard_enabled(&self.ctx)? || !scope_allowed_kind(&self.ctx, ec,self.punctuation)? { return Err(E_ACCESSDENIED.into()); }
        let insert: ITfInsertAtSelection = self.ctx.cast()?;
        let text:Vec<_>=self.text.encode_utf16().collect();
        let can_learn=self.policy.check(&self.ctx,ec)?;
        unsafe { insert.InsertTextAtSelection(ec, TF_IAS_NO_DEFAULT_COMPOSITION, &text)?; }
        self.receipt.set(Some(can_learn));
        Ok(())
    }
}