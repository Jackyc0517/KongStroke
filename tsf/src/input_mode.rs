use windows::{Win32::UI::Input::KeyboardAndMouse::*, core::w};
use crate::popup::{PREFERENCES,user_dword};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Shortcut { #[default] Off, LeftShift, RightShift, AltGrave }
impl Shortcut {
    pub(crate) fn saved(n:u32)->Self {match n {1=>Self::LeftShift,2=>Self::RightShift,3=>Self::AltGrave,_=>Self::Off}}
}
#[derive(Clone, Copy, Default)]
pub(crate) struct Options {pub flipped:bool,pub shortcut:Shortcut}
impl Options {
    pub fn configured()->Self { Self {flipped:user_dword(PREFERENCES,w!("StrokeLayout"))==Some(1),shortcut:Shortcut::saved(user_dword(PREFERENCES,w!("ModeShortcut")).unwrap_or_default())} }
    pub fn remap(self,key:usize)->usize {
        if !self.flipped {return key;}
        b"JKLUIO".iter().position(|&k| usize::from(k)==key).map_or(key,|i|usize::from(b"UIOJKL"[i]))
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Shift {Left,Right,Unknown}
impl Shift {
    pub fn of(vk:usize,flags:isize)->Option<Self> {match (vk,(flags>>16)&0xff) {
        (0xa0,_)|(0x10,0x2a)=>Some(Self::Left), (0xa1,_)|(0x10,0x36)=>Some(Self::Right), (0x10,_)=>Some(Self::Unknown), _=>None,
    }}
    fn matches(self,shortcut:Shortcut)->bool {matches!((self,shortcut),(Self::Left,Shortcut::LeftShift)|(Self::Right,Shortcut::RightShift))}
}
#[derive(Default)]
pub(crate) struct Tap {shift:Option<Shift>, used:bool}
impl Tap {
    pub fn down(&mut self,side:Option<Shift>,clean:bool,repeated:bool) {
        let Some(side)=side else { self.used=true;return; };
        if let Some(previous)=self.shift { if previous!=side || !clean {self.used=true;} }
        else if !repeated {self.shift=Some(side);self.used=!clean;}
    }
    pub fn triggers(&self,side:Shift,choice:Shortcut)->bool {self.shift==Some(side)&&!self.used&&side.matches(choice)}
    pub fn release(&mut self,side:Shift,choice:Shortcut)->bool {
        let toggle=self.triggers(side,choice);
        if self.shift==Some(side) {*self=Self::default();}
        toggle
    }
}
pub(crate) fn repeat(flags:isize)->bool {flags & (1<<30)!=0}
pub(crate) fn down(key:VIRTUAL_KEY)->bool {(unsafe{GetKeyState(i32::from(key.0))})<0}
pub(crate) fn alt_grave(vk:usize,choice:Shortcut)->bool {
    choice==Shortcut::AltGrave && vk==0xc0 && down(VK_MENU) && ![VK_CONTROL,VK_SHIFT,VK_LWIN,VK_RWIN,VK_RMENU].into_iter().any(down)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Punctuation {Mark(char),DoubleQuote,SingleQuote}
impl Punctuation {
    pub fn output(self,double_open:bool,single_open:bool)->char {match self {Self::Mark(ch)=>ch,Self::DoubleQuote=>if double_open {'」'} else {'「'},Self::SingleQuote=>if single_open {'』'} else {'『'}}}
}
pub(crate) fn punctuation(vk:usize)->Option<Punctuation> {
    // Use the active keyboard layout without disturbing its dead-key state. Restrict to
    // the ordinary punctuation positions and shifted number row, not arbitrary letters.
    if !matches!(vk,0xba..=0xc0|0xdb..=0xdf|0xe2|0x30..=0x39) {return None;}
    let vk=vk as u32;
    let mut keys=[0;256];let mut result=[0;4];
    let n=unsafe {
        GetKeyboardState(&mut keys).ok()?;
        let layout=Some(GetKeyboardLayout(0));
        let scan=MapVirtualKeyExW(vk,MAPVK_VK_TO_VSC,layout);
        ToUnicodeEx(vk,scan,&keys,&mut result,4,layout)
    };
    if n!=1 {return None;}
    use Punctuation::*;
    Some(Mark(match char::from_u32(u32::from(result[0]))? {
        ','=>'，','.'=>'。','?'=>'？','!'=>'！',':'=>'：',';'=>'；','('=>'（',')'=>'）','['=>'【',']'=>'】','<'=>'《','>'=>'》','\\'=>'、',
        '"'=>return Some(DoubleQuote),'\''=>return Some(SingleQuote),_=>return None,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn swapped_rows_keep_all_strokes_and_keys_outside_layout() {
        let flipped=Options {flipped:true,..Default::default()};
        assert_eq!(b"JKLUIO".map(|k|flipped.remap(k as usize) as u8),*b"UIOJKL");
        assert_eq!(flipped.remap(b'Q' as usize),b'Q' as usize);
    }
    #[test]
    fn only_selected_uncombined_shift_release_toggles() {
        let mut tap=Tap::default();
        for choice in [Shortcut::Off,Shortcut::RightShift,Shortcut::AltGrave] {
            tap.down(Some(Shift::Left),true,false);assert!(!tap.release(Shift::Left,choice));
        }
        tap.down(Some(Shift::Left),true,false);tap.down(None,true,false);
        assert!(!tap.release(Shift::Left,Shortcut::LeftShift));
        tap.down(Some(Shift::Right),true,false);tap.down(Some(Shift::Left),true,false);
        assert!(!tap.release(Shift::Right,Shortcut::RightShift));
        tap.down(Some(Shift::Right),true,false);tap.down(Some(Shift::Right),true,true);
        assert!(tap.release(Shift::Right,Shortcut::RightShift));
        assert!(!tap.release(Shift::Right,Shortcut::RightShift));
        assert_eq!(Shortcut::saved(u32::MAX),Shortcut::Off);
    }
}
