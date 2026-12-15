use windows::{Win32::UI::WindowsAndMessaging::{SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW},core::{BOOL,w}};

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(super) enum Animation { Fade, Pop, Off }
impl Animation {
    pub(super) fn configured()->Self {
        let mut enabled=BOOL(0);
        let result=unsafe {SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION,0,Some((&mut enabled as *mut BOOL).cast()),SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0))};
        if result.is_err() || !enabled.as_bool(){return Self::Off;}
        match super::user_dword(super::PREFERENCES,w!("Animation")) {
            Some(1)=>Self::Pop, Some(2)=>Self::Off, _=>Self::Fade,
        }
    }
    pub(super) fn duration(self,enter:bool)->u64 {
        match (self,enter){(Self::Fade,true)=>145,(Self::Fade,false)=>105,(Self::Pop,true)=>75,(Self::Pop,false)=>55,_=>0}
    }
    pub(super) fn sample(self,enter:bool,elapsed:u64,from:(u8,i32),towards:i32)->(u8,i32,bool) {
        let duration=self.duration(enter);
        if elapsed>=duration {return (if enter{255}else{0},0,true);}
        let t=elapsed as f32/duration as f32;
        if self==Self::Fade {
            let ease=t*t*(3.-2.*t);
            let a=f32::from(from.0);
            let opacity=if enter{a+(255.-a)*ease}else{a*(1.-ease)};
            return (opacity.round() as u8,0,false);
        }
        if enter {
            let u=1.-t;
            let opacity=(255.-(255.-f32::from(from.0))*u*u*u).round() as u8;
            // A small overshoot on the caret side; fade mode never changes the anchor.
            let y=if self==Self::Pop{(from.1 as f32*u*u*(1.-3.8*t)).round() as i32}else{0};
            (opacity,y,false)
        } else {
            let p=t*t;
            let y=if self==Self::Pop{(from.1 as f32+(towards-from.1) as f32*p).round() as i32}else{0};
            ((f32::from(from.0)*(1.-p)).round() as u8,y,false)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fade_mid_frames_are_visible_without_positional_motion() {
        assert!(Animation::Fade.duration(true)>=130 && Animation::Fade.duration(false)>=95);
        let (a,y,done)=Animation::Fade.sample(true,60,(72,0),6);
        assert!((110..=196).contains(&a) && y==0 && !done);
        let (a,y,done)=Animation::Fade.sample(false,52,(255,0),6);
        assert!((90..=170).contains(&a) && y==0 && !done);
    }
    #[test]
    fn fast_pop_is_preserved() {
        assert_eq!((Animation::Pop.duration(true),Animation::Pop.duration(false)),(75,55));
        assert_eq!((Animation::Fade.duration(true),Animation::Fade.duration(false)),(145,105));
    }

    #[test]
    fn both_effects_finish_and_only_pop_moves() {
        assert_eq!(Animation::Fade.sample(true,0,(212,-6),-6),(212,0,false));
        assert_eq!(Animation::Fade.sample(true,145,(72,0),0),(255,0,true));
        assert_eq!(Animation::Fade.sample(false,105,(255,0),0),(0,0,true));
        assert_eq!(Animation::Pop.sample(true,0,(225,-6),-6),(225,-6,false));
        assert!(Animation::Pop.sample(true,34,(225,-6),-6).1>0);
        assert!(Animation::Pop.sample(false,40,(255,0),-6).1<0);
        assert_eq!(Animation::Pop.sample(false,55,(255,0),-6),(0,0,true));
        assert_eq!(Animation::Off.sample(true,0,(0,0),0),(255,0,true));
    }
}
