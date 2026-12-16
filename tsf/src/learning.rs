//! Local per-character counts. No raw input, timestamps, app names, or network.
use crate::popup::{PREFERENCES,read_user_dword,user_dword};
use std::{collections::HashMap, ptr::null_mut};
use windows::core::{PCWSTR,w};
#[cfg(feature="trial")]
const COUNTS:PCWSTR=w!(r"Software\HKStrokeTrial\CommonCharacterCountsV1");
#[cfg(not(feature="trial"))]
const COUNTS:PCWSTR=w!(r"Software\HKStrokeSandboxTest\CommonCharacterCountsV1");
#[derive(Copy,Clone)]
pub(crate) struct Learner{prefs:PCWSTR,counts:PCWSTR,#[cfg(test)] fixture:bool}
impl Default for Learner{fn default()->Self{Self{prefs:PREFERENCES,counts:COUNTS,#[cfg(test)] fixture:false}}}
#[link(name="advapi32")]
unsafe extern "system"{
    fn RegSetKeyValueW(key:isize,path:PCWSTR,name:PCWSTR,kind:u32,data:*const core::ffi::c_void,len:u32)->i32;
    fn RegOpenKeyExW(key:isize,path:PCWSTR,options:u32,access:u32,out:*mut isize)->i32;
    fn RegEnumValueW(key:isize,index:u32,name:*mut u16,name_len:*mut u32,reserved:*mut u32,kind:*mut u32,data:*mut u8,data_len:*mut u32)->i32;
    fn RegCloseKey(key:isize)->i32;
}
#[link(name="kernel32")]
unsafe extern "system"{
    fn CreateMutexW(attrs:*const core::ffi::c_void,initial:i32,name:PCWSTR)->isize;
    fn WaitForSingleObject(handle:isize,millis:u32)->u32;
    fn ReleaseMutex(handle:isize)->i32;
    fn CloseHandle(handle:isize)->i32;
}
const HKCU:isize=0x80000001u32 as i32 as isize;
fn set(path:PCWSTR,name:PCWSTR,n:u32)->bool {
    unsafe{RegSetKeyValueW(HKCU,path,name,4,(&n as *const u32).cast(),4)==0}
}
struct Writer(isize);
impl Writer {
    fn try_enter()->Option<Self>{
        let h=unsafe{CreateMutexW(core::ptr::null(),0,w!(r"Local\KongStroke.CommonChars.V1"))};
        if h==0{return None;}
        if matches!(unsafe{WaitForSingleObject(h,0)},0|0x80){Some(Self(h))}
        else{unsafe{CloseHandle(h);};None}
    }
}
impl Drop for Writer{fn drop(&mut self){unsafe{ReleaseMutex(self.0);CloseHandle(self.0);}}}
fn name(ch:char)->[u16;7]{
    let mut out=[0;7]; let n=ch as u32;
    for (i,cell) in out[..6].iter_mut().enumerate(){*cell=u16::from(b"0123456789ABCDEF"[((n>>(4*(5-i)))&15) as usize]);}
    out
}
struct CountKey(isize);
impl Drop for CountKey{fn drop(&mut self){unsafe{RegCloseKey(self.0);}}}
fn decode_count_name(words:&[u16;7])->Option<char>{
    let mut scalar=0;
    for &unit in &words[..6]{
        let digit=char::from_u32(unit as u32)?.to_digit(16)?;
        scalar=scalar*16+digit;
    }
    char::from_u32(scalar)
}
impl Learner {
    pub fn enabled(self)->bool{
        #[cfg(test)]
        if !self.fixture{return false;}
        matches!(read_user_dword(self.prefs,w!("LearnCommonCharacters")),Ok(1)|Err(2|3))
    }
    pub fn count(self,ch:char)->u32{user_dword(self.counts,PCWSTR(name(ch).as_ptr())).unwrap_or(0)}
    pub fn snapshot(self)->HashMap<char,u32>{
        let mut counts=HashMap::new();
        if !self.enabled(){return counts;}
        let mut handle=0;
        // KEY_QUERY_VALUE only: reading the ranking never creates a key.
        if unsafe{RegOpenKeyExW(HKCU,self.counts,0,1,&mut handle)}!=0{return counts;}
        let key=CountKey(handle);
        // A valid Unicode scalar is encoded as a six-digit value name.
        // Read this small table once per eligible composition, not once per candidate.
        for index in 0..=0x10ffff {
            let mut value_name=[0u16;7];
            let mut name_len=value_name.len() as u32;
            let mut data=0u32;
            let mut data_len=4;
            let mut kind=0;
            let status=unsafe{RegEnumValueW(key.0,index,value_name.as_mut_ptr(),&mut name_len,null_mut(),&mut kind,(&mut data as *mut u32).cast(),&mut data_len)};
            match status {
                0 if kind==4 && data_len==4 && name_len==6 && data!=0 => {
                    if let Some(ch)=decode_count_name(&value_name){counts.insert(ch,data);}
                }
                0|234 => {} // Invalid value or ERROR_MORE_DATA; skip rather than resize for foreign data.
                _ => break, // End of key, denied, or deleted while reading.
            }
        }
        counts
    }
    pub fn record_confirmed(self,pattern:&str,ch:char,private_or_unverified:bool){
        if private_or_unverified || !self.enabled() || !hk_stroke_preview::is_learnable_character(pattern,ch){return;}
        let Some(_writer)=Writer::try_enter() else{return;};
        if !self.enabled(){return;}
        let key=name(ch); let old=self.count(ch);
        let _=set(self.counts,PCWSTR(key.as_ptr()),old.saturating_add(1));
    }
    #[cfg(test)]
    pub(crate) fn fixture(prefs:PCWSTR,counts:PCWSTR)->Self {Self{prefs,counts,fixture:true}}
}
#[cfg(test)]
mod tests{
    use super::*;
    #[link(name="advapi32")] unsafe extern "system"{fn RegDeleteTreeW(key:isize,path:PCWSTR)->i32;}
    #[test]
    fn confirmed_prefix_selection_counts_but_unverified_and_unmatched_do_not(){
        let path=format!(r"Software\KongStrokeLearningPrefixTest-{}",std::process::id());
        let prefs:Vec<u16>=path.encode_utf16().chain([0]).collect();
        let counts:Vec<u16>=format!(r"{path}\Counts").encode_utf16().chain([0]).collect();
        let data=Learner::fixture(PCWSTR(prefs.as_ptr()),PCWSTR(counts.as_ptr()));
        struct Cleanup(PCWSTR);
        impl Drop for Cleanup{fn drop(&mut self){unsafe{RegDeleteTreeW(HKCU,self.0);}}}
        let _cleanup=Cleanup(data.prefs);
        data.record_confirmed("251",'曰',true);
        data.record_confirmed("25*",'曰',false);
        data.record_confirmed("111",'曰',false);
        assert_eq!(data.count('曰'),0);
        data.record_confirmed("251",'曰',false);
        assert_eq!(data.count('曰'),1);
        assert!(set(data.counts,w!("00D800"),11)); // UTF-16 surrogate is not a character.
        assert!(set(data.counts,w!("non-conforming-registry-value"),19));
        assert!(set(data.counts,w!("020089"),2)); // A non-BMP character still has six hex digits.
        assert_eq!(data.snapshot(),HashMap::from([('曰',1),('𠂉',2)]));
        assert!(set(data.prefs,w!("LearnCommonCharacters"),0));
        data.record_confirmed("251",'曰',false);
        assert_eq!(data.count('曰'),1);
        assert!(data.snapshot().is_empty());
    }
    #[test]
    fn default_on_except_when_disabled_or_ineligible(){
        let path=format!(r"Software\KongStrokeLearningTest-{}",std::process::id());
        let prefs:Vec<u16>=path.encode_utf16().chain([0]).collect();
        let counts:Vec<u16>=format!(r"{path}\Counts").encode_utf16().chain([0]).collect();
        let data=Learner::fixture(PCWSTR(prefs.as_ptr()),PCWSTR(counts.as_ptr()));
        struct Cleanup(PCWSTR);
        impl Drop for Cleanup{fn drop(&mut self){unsafe{RegDeleteTreeW(HKCU,self.0);}}}
        let _cleanup=Cleanup(data.prefs);
        assert!(data.enabled(),"missing preference must default to enabled");
        assert!(set(data.prefs,w!("LearnCommonCharacters"),42));
        assert!(!data.enabled(),"invalid preference fails closed");
        assert!(set(data.prefs,w!("LearnCommonCharacters"),0));
        data.record_confirmed("2511",'曰',false);
        assert_eq!(data.count('曰'),0);
        assert!(set(data.prefs,w!("LearnCommonCharacters"),1));
        data.record_confirmed("251",'曰',true);
        data.record_confirmed("25*1",'曰',false);
        assert_eq!(data.count('曰'),0);
        data.record_confirmed("2511",'曰',false);
        assert_eq!(Learner::fixture(data.prefs,data.counts).count('曰'),1);
        assert!(set(data.prefs,w!("LearnCommonCharacters"),0));
        data.record_confirmed("2511",'曰',false);
        assert_eq!(data.count('曰'),1);
    }
}