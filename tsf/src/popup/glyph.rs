use super::named_font;
use std::{collections::HashMap, sync::{Mutex, OnceLock}};
use windows::Win32::{Foundation::{COLORREF, RECT, SIZE}, Graphics::Gdi::*};
use windows::core::PCWSTR;

const FACES: &[&str] = &["MingLiU_HKSCS-ExtB", "MingLiU-ExtB", "MingLiU_HKSCS", "Microsoft JhengHei UI", "SimSun-ExtB"];
const CMAP: u32 = u32::from_le_bytes(*b"cmap");
type Group=(u32,u32,u32);
static MAPS: OnceLock<Mutex<HashMap<&'static str, Vec<Group>>>> = OnceLock::new();

fn short(src:&[u8], at:usize) -> Option<u16> { Some(u16::from_be_bytes(src.get(at..at.checked_add(2)?)?.try_into().ok()?)) }
fn long(src:&[u8], at:usize) -> Option<u32> { Some(u32::from_be_bytes(src.get(at..at.checked_add(4)?)?.try_into().ok()?)) }
fn format12(cmap:&[u8]) -> Option<Vec<Group>> {
    for i in 0..short(cmap,2)? as usize {
        let record=4+i*8;
        let (platform,encoding)=(short(cmap,record)?,short(cmap,record+2)?);
        if platform!=0 && (platform,encoding)!=(3,10) { continue; }
        let at=long(cmap,record+4)? as usize;
        if short(cmap,at)!=Some(12) { continue; }
        let length=long(cmap,at+4)? as usize;
        let table=cmap.get(at..at.checked_add(length)?)?;
        let count=long(table,12)? as usize;
        if count>(length.saturating_sub(16)/12) { return None; }
        let mut groups=Vec::with_capacity(count);
        for j in 0..count {
            let at=16+j*12;
            let group=(long(table,at)?,long(table,at+4)?,long(table,at+8)?);
            if group.0>group.1 || groups.last().is_some_and(|prev:&Group|prev.1>=group.0) { return None; }
            groups.push(group);
        }
        return Some(groups);
    }
    None
}
fn cmap12_glyph(dc:HDC,face:&'static str, scalar:u32) -> Option<u16> {
    let cache=MAPS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut cache=cache.lock().ok()?;
    let groups=cache.entry(face).or_insert_with(|| {
        let n=unsafe { GetFontData(dc,CMAP,0,None,0) };
        if !(16..=4*1024*1024).contains(&n) { return Vec::new(); }
        let mut data=vec![0u8;n as usize];
        if unsafe { GetFontData(dc,CMAP,0,Some(data.as_mut_ptr().cast()),n) }!=n { return Vec::new(); }
        format12(&data).unwrap_or_default()
    });
    let at=groups.partition_point(|x|x.1<scalar);
    let &(lo,_,index)=groups.get(at)?;
    let glyph=u16::try_from(index.checked_add(scalar.checked_sub(lo)?)?).ok()?;
    (glyph>0 && glyph<0xffff).then_some(glyph)
}
fn glyph_id(dc:HDC,face:&'static str,ch:char) -> Option<u16> {
    let point=ch as u32;
    if point>0xffff { return cmap12_glyph(dc,face,point); }
    let raw=point as u16;
    let mut index=0xffffu16;
    let ok=unsafe { GetGlyphIndicesW(dc,PCWSTR(&raw),1,&mut index,GGI_MARK_NONEXISTING_GLYPHS) };
    (ok==1 && index!=0 && index!=0xffff).then_some(index)
}

pub(super) struct Fonts { base:HFONT, fallback:Vec<(&'static str,HFONT)>, size:i32 }
impl Fonts {
    pub(super) fn new(base:HFONT,size:i32) -> Self { Self {base,fallback:Vec::new(),size} }
    pub(super) fn draw(&mut self,dc:HDC,area:RECT,ch:char,color:COLORREF) -> bool {
        if draw_with(dc,self.base,"Microsoft JhengHei UI",area,ch,color) { return true; }
        for &face in FACES {
            if face=="Microsoft JhengHei UI" {continue;}
            let f=if let Some((_,font))=self.fallback.iter().find(|(name,_)|*name==face){*font}else{
                let font=named_font(face,self.size);
                self.fallback.push((face,font));
                font
            };
            if draw_with(dc,f,face,area,ch,color) {return true;}
        }
        false
    }
}
impl Drop for Fonts { fn drop(&mut self){ for &(_,f) in &self.fallback { if !f.0.is_null(){unsafe {let _=DeleteObject(f.into());}} } } }
fn draw_with(dc:HDC,font:HFONT,face:&'static str,area:RECT,ch:char,color:COLORREF)->bool {
    if font.0.is_null(){return false;}
    let prev=unsafe { SelectObject(dc,font.into()) };
    if prev.0.is_null() || prev.0 as isize == -1 {return false;}
    let rendered=if let Some(glyph)=glyph_id(dc,face,ch){
        let mut measured=SIZE::default();
        unsafe {
            if GetTextExtentPointI(dc,&[glyph],&mut measured).as_bool() && measured.cx>0 && measured.cy>0 {
                SetTextColor(dc,color);
                let x=area.left+(area.right-area.left-measured.cx)/2;
                let y=area.top+(area.bottom-area.top-measured.cy)/2;
                ExtTextOutW(dc,x,y,ETO_GLYPH_INDEX|ETO_CLIPPED,Some(&area),PCWSTR(&glyph),1,None).as_bool()
            } else {false}
        }
    }else{false};
    unsafe {SelectObject(dc,prev);}
    rendered
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_a_supplementary_unicode_font_group() {
        let mut data=vec![0,0,0,1,0,3,0,10,0,0,0,12,0,12,0,0];
        for v in [28u32,0,1,0x20089,0x2008a,22] { data.extend(v.to_be_bytes()); }
        assert_eq!(format12(&data),Some(vec![(0x20089,0x2008a,22)]));
        data.pop(); assert!(format12(&data).is_none());
    }
}
