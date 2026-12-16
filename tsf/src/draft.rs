use crate::{ModuleLease, service::{WriteLearning, keyboard_enabled, scope_allowed, selection_range}};
use std::{cell::{Cell, RefCell}, mem::ManuallyDrop, rc::{Rc, Weak}};
use windows::{Win32::{Foundation::{E_ACCESSDENIED,E_FAIL,E_UNEXPECTED},UI::TextServices::*},core::{Interface,Ref,Result,implement}};

#[derive(Clone)]
struct Live { ctx:ITfContext, tid:u32, composition:ITfComposition, preview:Vec<u16> }
type Slot=RefCell<Option<Live>>;

#[derive(Default)]
pub(crate) struct Draft { live: Rc<Slot> }
impl Draft {
    pub(crate) fn active(&self)->bool { self.live.borrow().is_some() }
    pub(crate) fn update(&self, ctx:&ITfContext, tid:u32, text:&str)->Result<()> {
        if text.is_empty() {return self.finish("");}
        let before=self.live.borrow().clone();
        if before.as_ref().is_some_and(|x|&x.ctx!=ctx){return Err(E_UNEXPECTED.into());}
        self.run(ctx,tid,Edit::Update(before,text.encode_utf16().collect()),TF_ES_SYNC)
    }
    pub(crate) fn finish(&self,replacement:&str)->Result<()> {
        let before=self.live.borrow().clone();
        let Some(before)=before else {return Ok(());};
        self.run(&before.ctx.clone(),before.tid,Edit::Finish(before,replacement.encode_utf16().collect(),None),TF_ES_SYNC)
    }
    pub(crate) fn finish_confirmed(&self,ctx:&ITfContext,tid:u32,text:&str,policy:WriteLearning)->Result<bool> {
        let before=self.live.borrow().clone().ok_or(E_UNEXPECTED)?;
        if &before.ctx!=ctx || before.tid!=tid {return Err(E_UNEXPECTED.into());}
        let receipt=Rc::new(Cell::new(None));
        self.run(ctx,tid,Edit::Finish(before,text.encode_utf16().collect(),Some((policy,receipt.clone()))),TF_ES_SYNC)?;
        // A lost composition is a successful no-op for cleanup, but never a successful pick.
        receipt.get().ok_or_else(|| E_UNEXPECTED.into())
    }
    pub(crate) fn cancel(&self) {
        if self.finish("").is_ok() {return;}
        let before=self.live.borrow().clone();
        if let Some(before)=before {
            // If the focus change happens under a read lock, queue cleanup on the old context.
            let _=self.run(&before.ctx.clone(),before.tid,Edit::Finish(before,Vec::new(),None),TF_ES_ASYNC);
        }
    }
    fn run(&self,ctx:&ITfContext,tid:u32,op:Edit,when:TF_CONTEXT_EDIT_CONTEXT_FLAGS)->Result<()> {
        let session:ITfEditSession=Session{_lease:ModuleLease::new(),ctx:ctx.clone(),tid,slot:self.live.clone(),op}.into();
        unsafe {ctx.RequestEditSession(tid,&session,when|TF_ES_READWRITE)}?.ok()
    }
}

// The inner bool says whether the write edit session verified learning scope.
type CandidateReceipt=Rc<Cell<Option<bool>>>;
enum Edit { Update(Option<Live>,Vec<u16>), Finish(Live,Vec<u16>,Option<(WriteLearning,CandidateReceipt)>) }
#[implement(ITfEditSession)]
struct Session { _lease:ModuleLease,ctx:ITfContext,tid:u32,slot:Rc<Slot>,op:Edit }

fn owns(slot:&Slot,c:&ITfComposition)->bool {slot.borrow().as_ref().is_some_and(|x|&x.composition==c)}
fn take(slot:&Slot,c:&ITfComposition)->Option<Live> {if owns(slot,c){slot.borrow_mut().take()}else{None}}
fn match_preview(c:&ITfComposition,ec:u32,expected:&[u16])->Result<ITfRange> {
    let range=unsafe {c.GetRange()?};
    let mut buf=[0u16;65];
    let mut n=0;
    unsafe {range.GetText(ec,0,&mut buf,&mut n)?;}
    if buf.get(..n as usize)!=Some(expected) {return Err(E_FAIL.into());}
    Ok(range)
}
fn set_caret(ctx:&ITfContext,ec:u32,range:&ITfRange)->Result<()> {
    unsafe {
        let cursor=range.Clone()?;
        cursor.Collapse(ec,TF_ANCHOR_END)?;
        let mut selected=TF_SELECTION {range:ManuallyDrop::new(Some(cursor)),style:TF_SELECTIONSTYLE {ase:TF_AE_NONE,fInterimChar:false.into()}};
        let result=ctx.SetSelection(ec,std::slice::from_ref(&selected));
        ManuallyDrop::drop(&mut selected.range);
        result
    }
}
impl ITfEditSession_Impl for Session_Impl {
    fn DoEditSession(&self,ec:u32)->Result<()> {
        match &self.op {
            Edit::Update(previous,text) => {
                if !keyboard_enabled(&self.ctx)? || !scope_allowed(&self.ctx,ec)? {return Err(E_ACCESSDENIED.into());}
                let (composition,range)=if let Some(previous)=previous {
                    if !owns(&self.slot,&previous.composition){return Err(E_UNEXPECTED.into());}
                    (previous.composition.clone(),match_preview(&previous.composition,ec,&previous.preview)?)
                } else {
                    if self.slot.borrow().is_some(){return Err(E_UNEXPECTED.into());}
                    let range=selection_range(&self.ctx,ec)?.ok_or(E_FAIL)?;
                    if !unsafe {range.IsEmpty(ec)?}.as_bool() {return Err(E_ACCESSDENIED.into());}
                    let sink:ITfCompositionSink=Termination {_lease:ModuleLease::new(),slot:Rc::downgrade(&self.slot)}.into();
                    let owner:ITfContextComposition=self.ctx.cast()?;
                    let composition=unsafe {owner.StartComposition(ec,&range,&sink)?};
                    (composition,range)
                };
                if let Err(err)=unsafe {range.SetText(ec,0,text)} {
                    if previous.is_none(){let _=unsafe {composition.EndComposition(ec)};}
                    return Err(err);
                }
                *self.slot.borrow_mut()=Some(Live {ctx:self.ctx.clone(),tid:self.tid,composition:composition.clone(),preview:text.clone()});
                if let Ok(span)=unsafe {composition.GetRange()} {let _=set_caret(&self.ctx,ec,&span);}
                Ok(())
            }
            Edit::Finish(before,replacement,receipt) => {
                #[cfg(test)]
                if !replacement.is_empty() && crate::test_host::DROP_DRAFT_ON_FINISH.replace(false) {
                    let _=unsafe {before.composition.EndComposition(ec)};
                    take(&self.slot,&before.composition);
                }
                if !owns(&self.slot,&before.composition){return Ok(());}
                if !replacement.is_empty() && (!keyboard_enabled(&self.ctx)? || !scope_allowed(&self.ctx,ec)?) {return Err(E_ACCESSDENIED.into());}
                let range=match match_preview(&before.composition,ec,&before.preview) {Ok(r)=>r,Err(e)=>{
                    // An app modified the range. Never delete or overwrite content that is no longer ours.
                    let _=unsafe {before.composition.EndComposition(ec)};
                    take(&self.slot,&before.composition);
                    return Err(e);
                }};
                let can_learn=if let Some((policy,_))=receipt {policy.check(&self.ctx,ec)?} else {false};
                if !owns(&self.slot,&before.composition){return Ok(());}
                unsafe {range.SetText(ec,0,replacement)?;}
                if let Ok(span)=unsafe {before.composition.GetRange()} {let _=set_caret(&self.ctx,ec,&span);}
                // The sink must not erase the final text if the host calls it during EndComposition.
                take(&self.slot,&before.composition);
                unsafe {before.composition.EndComposition(ec)?;}
                if let Some((_,receipt))=receipt {receipt.set(Some(can_learn));}
                Ok(())
            }
        }
    }
}

#[implement(ITfCompositionSink)]
struct Termination { _lease:ModuleLease,slot:Weak<Slot> }
impl ITfCompositionSink_Impl for Termination_Impl {
    fn OnCompositionTerminated(&self,ec:u32,composition:Ref<ITfComposition>)->Result<()> {
        let (Some(slot),Some(c))=(self.slot.upgrade(),composition.as_ref()) else {return Ok(());};
        if let Some(live)=take(&slot,c) {
            if let Ok(range)=match_preview(c,ec,&live.preview) {unsafe {range.SetText(ec,0,&[])?;}}
        }
        Ok(())
    }
}
