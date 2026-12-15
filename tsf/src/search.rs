//! Stateless offline conversion for the TSF search contract.
use crate::{ModuleLease, state::{MAX_STROKES, SEARCH_LIMIT}};
use std::{cell::Cell, rc::Rc};
use windows::Win32::{Foundation::{E_INVALIDARG, E_POINTER, S_FALSE}, UI::TextServices::*};
use windows::core::{BSTR, Error, Result, implement};

pub(crate) fn function() -> ITfFnSearchCandidateProvider {
    Search { _lease: ModuleLease::new() }.into()
}

#[implement(ITfFnSearchCandidateProvider)]
struct Search { _lease: ModuleLease }
impl ITfFunction_Impl for Search_Impl {
    fn GetDisplayName(&self) -> Result<BSTR> { Ok(BSTR::from("港筆")) }
}
impl ITfFnSearchCandidateProvider_Impl for Search_Impl {
    fn GetSearchCandidates(&self, query: &BSTR, _: &BSTR) -> Result<ITfCandidateList> {
        // The exposed preedit is stroke glyphs. Read only the bounded query the
        // host supplied, never the document or another context's composition.
        let pattern = if query.len() <= MAX_STROKES {
            query.iter().map(|&u| match char::from_u32(u.into())? {
                '一' => Some('1'), '丨' => Some('2'), '丿' => Some('3'),
                '丶' => Some('4'), '乛' => Some('5'), '*' => Some('*'),
                key => hk_stroke_preview::key_to_stroke(key),
            }).collect::<Option<String>>()
        } else { None };
        let matches = pattern.map_or_else(Vec::new, |p| hk_stroke_preview::candidates(&p, SEARCH_LIMIT));
        Ok(SearchList { _lease: ModuleLease::new(), matches: Rc::from(matches) }.into())
    }
    fn SetResult(&self, _: &BSTR, _: &BSTR, _: &BSTR) -> Result<()> {
        // No collection or learning, including when the host sends an app ID.
        Ok(())
    }
}

#[implement(ITfCandidateList)]
struct SearchList { _lease: ModuleLease, matches: Rc<[char]> }
impl ITfCandidateList_Impl for SearchList_Impl {
    fn EnumCandidates(&self) -> Result<IEnumTfCandidates> { Ok(enumerator(self.matches.clone(), 0)) }
    fn GetCandidate(&self, i: u32) -> Result<ITfCandidateString> { entry(&self.matches, i as usize) }
    fn GetCandidateNum(&self) -> Result<u32> { Ok(self.matches.len() as u32) }
    fn SetResult(&self, _: u32, _: TfCandidateResult) -> Result<()> { Ok(()) }
}

#[implement(ITfCandidateString)]
struct Entry { _lease: ModuleLease, ch: char, index: u32 }
impl ITfCandidateString_Impl for Entry_Impl {
    fn GetString(&self) -> Result<BSTR> {
        let mut utf16 = [0; 2];
        Ok(BSTR::from_wide(self.ch.encode_utf16(&mut utf16)))
    }
    fn GetIndex(&self) -> Result<u32> { Ok(self.index) }
}
fn entry(matches: &[char], i: usize) -> Result<ITfCandidateString> {
    let ch = *matches.get(i).ok_or(E_INVALIDARG)?;
    Ok(Entry { _lease: ModuleLease::new(), ch, index: i as u32 }.into())
}

#[implement(IEnumTfCandidates)]
struct Candidates { _lease: ModuleLease, matches: Rc<[char]>, offset: Cell<usize> }
fn enumerator(matches: Rc<[char]>, offset: usize) -> IEnumTfCandidates {
    Candidates { _lease: ModuleLease::new(), matches, offset: Cell::new(offset) }.into()
}
impl IEnumTfCandidates_Impl for Candidates_Impl {
    fn Clone(&self) -> Result<IEnumTfCandidates> { Ok(enumerator(self.matches.clone(), self.offset.get())) }
    fn Next(&self, requested: u32, out: *mut Option<ITfCandidateString>, fetched: *mut u32) -> Result<()> {
        if (out.is_null() && requested != 0) || (fetched.is_null() && requested > 1) { return Err(E_POINTER.into()); }
        let start = self.offset.get();
        let count = (requested as usize).min(self.matches.len() - start);
        for i in 0..count {
            // Caller owns the output slots and the interface references placed in them.
            let value = entry(&self.matches, start + i)?;
            unsafe { out.add(i).write(Some(value)); }
        }
        self.offset.set(start + count);
        if !fetched.is_null() { unsafe { fetched.write(count as u32); } }
        if count < requested as usize { return Err(Error::from_hresult(S_FALSE)); }
        Ok(())
    }
    fn Reset(&self) -> Result<()> { self.offset.set(0); Ok(()) }
    fn Skip(&self, requested: u32) -> Result<()> {
        let start = self.offset.get();
        let count = (requested as usize).min(self.matches.len() - start);
        self.offset.set(start + count);
        if count < requested as usize { return Err(Error::from_hresult(S_FALSE)); }
        Ok(())
    }
}
