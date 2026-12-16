use super::{Options, Palette, PAGER_WIDTH};
use crate::state::Preview;
use windows::{Win32::{
    Foundation::{COLORREF, E_FAIL, RECT},
    Graphics::{Direct2D::{*, Common::*}, DirectWrite::*, Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM, Gdi::*},
},core::{IUnknown, PCWSTR, Result, w}};

const CANDIDATE_FACE: PCWSTR=w!("Source Han Sans HC");
static CANDIDATE_FONT: &[u8]=include_bytes!("../../assets/fonts/SourceHanSansHC-Regular.otf");

struct PrivateFontLoader {
    factory: IDWriteFactory5,
    loader: IDWriteInMemoryFontFileLoader,
}
impl Drop for PrivateFontLoader {
    fn drop(&mut self) {
        unsafe { let _=self.factory.UnregisterFontFileLoader(&self.loader); }
    }
}

pub(super) struct Renderer {
    target: ID2D1DCRenderTarget,
    candidate_collection: IDWriteFontCollection1,
    private_font: PrivateFontLoader,
}

#[derive(Clone, Copy)]
enum GlassEdge { #[cfg(test)] Original, SoftLight }

use super::GlassMaterial;

fn color(c: COLORREF) -> D2D1_COLOR_F {
    let c=c.0;
    D2D1_COLOR_F {r:(c&255) as f32/255.,g:((c>>8)&255) as f32/255.,b:((c>>16)&255) as f32/255.,a:1.}
}
fn rect(left:f32, top:f32, right:f32, bottom:f32)->D2D_RECT_F {D2D_RECT_F {left,top,right,bottom}}
fn dimmed(fg:COLORREF,bg:COLORREF)->COLORREF {
    let channel=|shift:u32| ((((fg.0>>shift)&255)+2_u32*((bg.0>>shift)&255))/3)<<shift;
    COLORREF(channel(0)|channel(8)|channel(16))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    #[test]
    fn mode_hint_renders_distinct_centered_glyphs_on_themed_rounded_tiles() -> Result<()> {
        let renderer=Renderer::new()?;
        let pixels=|english,palette| -> Result<Vec<u32>> {
            let image=renderer.render_mode_hint(english,32,palette)?;
            let mut dib=DIBSECTION::default();
            unsafe {
                let queried=GetObjectW(image.into(),std::mem::size_of::<DIBSECTION>() as i32,
                    Some((&mut dib as *mut DIBSECTION).cast()));
                let sample=if queried==std::mem::size_of::<DIBSECTION>() as i32 && !dib.dsBm.bmBits.is_null() {
                    Some(std::slice::from_raw_parts(dib.dsBm.bmBits.cast::<u32>(),32*32).to_vec())
                } else {None};
                let _=DeleteObject(image.into());
                sample.ok_or_else(||E_FAIL.into())
            }
        };
        let bg=|p:Palette| 0xff00_0000 | (p.bg.0&0xff)<<16 | p.bg.0&0xff00 | (p.bg.0>>16)&0xff;
        for palette in [super::super::LIGHT,super::super::DARK] {
            let zh=pixels(false,palette)?;
            let en=pixels(true,palette)?;
            for tile in [&zh,&en] {
                assert_eq!(tile[0]>>24,0);
                assert_eq!(tile[16*32+4],bg(palette));
                assert!((8..24).any(|y|(8..24).any(|x|tile[y*32+x]!=bg(palette))));
            }
            assert_ne!(zh,en);
        }
        Ok(())
    }

    #[test]
    fn glass_lab_transmits_more_without_dimming_the_selected_cell() -> Result<()> {
        let renderer=Renderer::new()?;
        let value=Preview {strokes:String::new(), candidates:"中嘢畀喎啱囉".chars().collect(),page:1,pages:2};
        for palette in [super::super::LIGHT,super::super::DARK] {
            let options=Options {info:false,size:22};
            let bitmaps=[
                renderer.render_lab(&value,294,38,96,palette,0),
                renderer.render(&value,294,38,96,palette,options,Some(super::super::GlassMaterial::Soft)),
                renderer.render(&value,294,38,96,palette,options,Some(super::super::GlassMaterial::Clear)),
            ];
            let measure=|image:Result<HBITMAP>| -> Result<(u32,u32,u32)> {
                let image=image?;
                let mut dib=DIBSECTION::default();
                unsafe {
                    let result=GetObjectW(image.into(),std::mem::size_of::<DIBSECTION>() as i32,Some((&mut dib as *mut DIBSECTION).cast()));
                    assert_eq!(result,std::mem::size_of::<DIBSECTION>() as i32);
                    let px=std::slice::from_raw_parts(dib.dsBm.bmBits.cast::<u32>(),294*38);
                    let sample=(px[19*294+279]>>24,px[19*294+5],px[0]>>24);
                    let _=DeleteObject(image.into());
                    Ok(sample)
                }
            };
            let [base,soft,clear]=bitmaps.map(measure);
            let (base,soft,clear)=(base?,soft?,clear?);
            assert!((73..=75).contains(&soft.0) && (35..=37).contains(&clear.0));
            assert!(base.0>soft.0 && soft.0>clear.0,"background alpha: {base:?} {soft:?} {clear:?}");
            assert!(base.0-clear.0>=60,"clear must be materially more transmissive");
            assert_eq!(base.1>>24,255);
            assert_eq!(base.1,soft.1);
            assert_eq!(base.1,clear.1);
            assert_eq!([base.2,soft.2,clear.2],[0;3]);
        }
        Ok(())
    }

    #[test]
    fn candidate_face_covers_the_whole_dictionary_without_fallback() -> Result<()> {
        let renderer=Renderer::new()?;
        let format=renderer.candidate_format(22.)?;
        let mut name=vec![0;unsafe {format.GetFontFamilyNameLength()} as usize+1];
        unsafe {format.GetFontFamilyName(&mut name)?;}
        assert_eq!(String::from_utf16_lossy(&name[..name.len()-1]),"Source Han Sans HC");
        let simplified:HashSet<_>=include_str!("../../../data/characters-simplified.txt").lines()
            .filter(|s|!s.starts_with('#')).flat_map(str::chars).collect();
        let points:HashSet<u32>=include_str!("../../../data/sequence-characters.txt").lines()
            .filter(|s|!s.starts_with('#')).filter_map(|s|s.split_once('\t'))
            .flat_map(|(_,s)|s.chars()).filter(|c|!simplified.contains(c)).map(u32::from).collect();
        assert!(points.contains(&0x20089) && points.contains(&0x7dd5));
        let points:Vec<_>=points.into_iter().collect();
        let mut glyphs=vec![0u16;points.len()];
        unsafe {
            let collection=format.GetFontCollection()?;
            assert_eq!(collection.GetFontFamilyCount(),1,"must use the private collection");
            let family=collection.GetFontFamily(0)?;
            let source=family.GetFirstMatchingFont(DWRITE_FONT_WEIGHT_NORMAL,DWRITE_FONT_STRETCH_NORMAL,DWRITE_FONT_STYLE_NORMAL)?.CreateFontFace()?;
            source.GetGlyphIndices(points.as_ptr(),points.len() as u32,glyphs.as_mut_ptr())?;
        }
        let missing:Vec<_>=points.iter().zip(&glyphs).filter_map(|(&point,&glyph)|(glyph==0).then_some(point)).collect();
        assert!(missing.is_empty(),"{} uncovered: {:X?}",missing.len(),missing);
        println!("Private Source Han Sans HC face mapped all {} dictionary code points",points.len());
        Ok(())
    }
}

fn render_bitmap(w:i32,h:i32,paint:impl FnOnce(HDC)->Result<()>)->Result<HBITMAP> {
    // BGRA and geometry stay at actual device pixels.
    if w<1 || h<1 { return Err(E_FAIL.into()); }
    let mut data=std::ptr::null_mut();
    let info=BITMAPINFO {bmiHeader:BITMAPINFOHEADER {
        biSize:std::mem::size_of::<BITMAPINFOHEADER>() as u32,biWidth:w,biHeight:-h,
        biPlanes:1,biBitCount:32,biCompression:BI_RGB.0,..Default::default()
    },..Default::default()};
    unsafe {
        let bmp=CreateDIBSection(None,&info,DIB_RGB_COLORS,&mut data,None,0)?;
        let dc=CreateCompatibleDC(None);
        if dc.is_invalid(){let _=DeleteObject(bmp.into());return Err(E_FAIL.into());}
        let old=SelectObject(dc,bmp.into());
        let result=if old.is_invalid(){Err(E_FAIL.into())} else {paint(dc)};
        SelectObject(dc,old); let _=DeleteDC(dc);
        if let Err(e)=result {let _=DeleteObject(bmp.into());return Err(e);}
        Ok(bmp)
    }
}

impl Renderer {
    #[cfg(test)]
    pub(super) fn render_lab(&self,value:&Preview,w:i32,h:i32,dpi:i32,p:Palette,demo:usize)->Result<HBITMAP> {
        let options=Options { info:false,size:22 };
        match demo {
            0 => self.render_inner(value,w,h,dpi,p,options,Some((0.45,GlassEdge::Original))), // 10.5.3 at maximum.
            1 => self.render(value,w,h,dpi,p,options,Some(GlassMaterial::Soft)),
            2 => self.render(value,w,h,dpi,p,options,Some(GlassMaterial::Clear)),
            _ => Err(E_FAIL.into()),
        }
    }
    pub(super) fn new() -> Result<Self> {
        unsafe {
            let d2d:ID2D1Factory=D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED,None)?;
            let target=d2d.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
                r#type:D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat:D2D1_PIXEL_FORMAT {format:DXGI_FORMAT_B8G8R8A8_UNORM,alphaMode:D2D1_ALPHA_MODE_PREMULTIPLIED},
                dpiX:96.,dpiY:96.,..Default::default()
            })?;
            let factory:IDWriteFactory5=DWriteCreateFactory(DWRITE_FACTORY_TYPE_ISOLATED)?;
            let loader=factory.CreateInMemoryFontFileLoader()?;
            factory.RegisterFontFileLoader(&loader)?;
            let private_font=PrivateFontLoader {factory,loader};
            let factory=&private_font.factory;
            // A null owner tells DirectWrite to copy the buffer. The private font can never outlive its bytes.
            let file=private_font.loader.CreateInMemoryFontFileReference(factory,CANDIDATE_FONT.as_ptr().cast(),CANDIDATE_FONT.len() as u32,None::<&IUnknown>)?;
            let builder=factory.CreateFontSetBuilder()?;
            builder.AddFontFile(&file)?;
            let candidate_collection=factory.CreateFontCollectionFromFontSet(&builder.CreateFontSet()?)?;
            Ok(Self {target,candidate_collection,private_font})
        }
    }
    fn candidate_format(&self, size:f32)->Result<IDWriteTextFormat> {
        self.format(CANDIDATE_FACE,Some(&self.candidate_collection),size,DWRITE_TEXT_ALIGNMENT_CENTER)
    }
    fn format(&self, face:PCWSTR, collection:Option<&IDWriteFontCollection>, size:f32, align:DWRITE_TEXT_ALIGNMENT)->Result<IDWriteTextFormat> {
        unsafe {
            let fmt=self.private_font.factory.CreateTextFormat(face,collection,DWRITE_FONT_WEIGHT_NORMAL,DWRITE_FONT_STYLE_NORMAL,DWRITE_FONT_STRETCH_NORMAL,size,w!("zh-HK"))?;
            fmt.SetTextAlignment(align)?;
            fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            Ok(fmt)
        }
    }
    pub(super) fn render(&self, preview:&Preview,w:i32,h:i32,dpi:i32,p:Palette,options:Options,glass:Option<GlassMaterial>)->Result<HBITMAP> {
        let glass=glass.map(|value|(value.opacity(),GlassEdge::SoftLight));
        self.render_inner(preview,w,h,dpi,p,options,glass)
    }

    fn render_inner(&self, preview:&Preview,w:i32,h:i32,dpi:i32,p:Palette,options:Options,glass:Option<(f32,GlassEdge)>)->Result<HBITMAP> {
        render_bitmap(w,h,|dc|self.paint(dc,preview,w,h,dpi,p,options,glass))
    }

    pub(super) fn render_mode_hint(&self, english:bool, size:i32, p:Palette)->Result<HBITMAP> {
        let extent=size as f32;
        let radius=extent/4.;
        let format=self.candidate_format(extent/2.)?;
        let glyph=if english {'A' as u16} else {'中' as u16};
        render_bitmap(size,size,|dc| unsafe {
            let target=&self.target;
            target.BindDC(dc,&RECT {left:0,top:0,right:size,bottom:size})?;
            let brush=target.CreateSolidColorBrush(&color(p.line),None)?;
            target.BeginDraw();
            target.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            target.Clear(None);
            target.FillRoundedRectangle(&D2D1_ROUNDED_RECT {
                rect:rect(0.,0.,extent,extent),radiusX:radius,radiusY:radius
            },&brush);
            brush.SetColor(&color(p.bg));
            target.FillRoundedRectangle(&D2D1_ROUNDED_RECT {
                rect:rect(1.,1.,extent-1.,extent-1.),radiusX:radius-1.,radiusY:radius-1.
            },&brush);
            brush.SetColor(&color(p.ink));
            target.DrawText(&[glyph],&format,&rect(0.,0.,extent,extent),&brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,DWRITE_MEASURING_MODE_NATURAL);
            target.EndDraw(None,None)
        })
    }
    fn paint(&self,dc:HDC,value:&Preview,w:i32,h:i32,dpi:i32,p:Palette,options:Options,glass:Option<(f32,GlassEdge)>)->Result<()> {
        let scale=|x:f32| (x*dpi as f32/96.).round();
        let (width,height)=(w as f32,h as f32);
        let mid=scale(options.row_top() as f32);
        let pad=scale(6.);
        let radius=scale(12.).min(height/2.);
        let glyph=self.candidate_format(scale(options.size as f32))?;
        let small=self.format(w!("Segoe UI"),None,scale(10.),DWRITE_TEXT_ALIGNMENT_CENTER)?;
        let hint=self.format(w!("Microsoft JhengHei UI"),None,scale(14.),DWRITE_TEXT_ALIGNMENT_LEADING)?;
        let target=&self.target;
        unsafe {
            target.BindDC(dc,&RECT {left:0,top:0,right:w,bottom:h})?;
            let brush=target.CreateSolidColorBrush(&color(p.bg),None)?;
            let shape=|area:D2D_RECT_F,r:f32,c:COLORREF| {
                brush.SetColor(&color(c));
                target.FillRoundedRectangle(&D2D1_ROUNDED_RECT {rect:area,radiusX:r,radiusY:r},&brush);
            };
            let text=|message:&str,fmt:&IDWriteTextFormat,area:D2D_RECT_F,c:COLORREF| {
                if message.is_empty() || area.right<=area.left {return;}
                brush.SetColor(&color(c));
                let utf16:Vec<_>=message.encode_utf16().collect();
                target.DrawText(&utf16,fmt,&area,&brush,D2D1_DRAW_TEXT_OPTIONS_CLIP,DWRITE_MEASURING_MODE_NATURAL);
            };
            let highlight=if matches!(glass,Some((_,GlassEdge::SoftLight))) {
                let rim=target.CreateGradientStopCollection(&[
                    D2D1_GRADIENT_STOP {position:0.,color:D2D1_COLOR_F {r:1.,g:1.,b:1.,a:0.62}},
                    D2D1_GRADIENT_STOP {position:0.48,color:D2D1_COLOR_F {r:1.,g:1.,b:1.,a:0.14}},
                    D2D1_GRADIENT_STOP {position:1.,color:D2D1_COLOR_F {r:1.,g:1.,b:1.,a:0.25}},
                ],D2D1_GAMMA_2_2,D2D1_EXTEND_MODE_CLAMP)?;
                let mut ends=D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES::default();
                ends.endPoint.Y=height;
                Some(target.CreateLinearGradientBrush(&ends,None,&rim)?)
            }else{None};
            target.BeginDraw();
            target.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            target.Clear(None);
            if let Some((tint,edge))=glass {
                brush.SetOpacity(tint);
                shape(rect(0.,0.,width,height),radius,p.bg);
                let outline=D2D1_ROUNDED_RECT {rect:rect(0.5,0.5,width-0.5,height-0.5),radiusX:radius,radiusY:radius};
                match edge {
                    #[cfg(test)]
                    GlassEdge::Original => {
                        brush.SetOpacity(0.72);
                        brush.SetColor(&color(p.line));
                        target.DrawRoundedRectangle(&outline,&brush,1.,None);
                    }
                    GlassEdge::SoftLight => {
                        brush.SetColor(&color(COLORREF(0)));
                        brush.SetOpacity(0.17);
                        target.DrawRoundedRectangle(&outline,&brush,1.,None);
                        if let Some(rim)=&highlight {target.DrawRoundedRectangle(&outline,rim,1.,None);}
                    }
                }
                brush.SetOpacity(1.);
            }else{
                shape(rect(0.,0.,width,height),radius,p.line);
                shape(rect(1.,1.,width-1.,height-1.),(radius-1.).max(0.),p.bg);
            }
            if options.info {
                let page=(width-scale(55.)).max(width*0.6);
                text(&value.strokes,&hint,rect(pad+scale(5.),1.,page,mid),p.ink);
                text(&format!("{} / {}",value.page,value.pages),&small,rect(page,1.,width-pad,mid),p.muted);
                shape(rect(pad,mid,width-pad,mid+1.),0.,p.line);
            }
            if value.candidates.is_empty(){
                text("冇符合嘅候選",&hint,rect(pad+scale(4.),mid,width-pad,height),p.muted);
            } else {
                // Reserve the slot even on a single page so the last candidate does not shift when pages appear.
                let pager=scale(PAGER_WIDTH as f32).min(width/4.);
                let step=(width-pad*2.-pager)/value.candidates.len() as f32;
                let gap=scale(6.).min(step*0.16);
                for (i,ch) in value.candidates.iter().enumerate(){
                    let x=(pad+step*i as f32).round();
                    let right=(pad+step*(i+1) as f32-gap).round();
                    let first=i==0;
                    if first {
                        let inset=scale(2.);
                        let left=if options.info{x}else{inset};
                        let y=if options.info{mid+scale(3.)}else{inset};
                        // Widen only the painted selection, leaving the glyph and the next cell fixed.
                        let extra=if options.info{0.}else{scale(4.).min((gap-inset).max(0.))};
                        let pick_right=right+extra;
                        shape(rect(left,y,pick_right,height-inset),scale(10.).min((pick_right-left)/2.).max(0.),p.pick);
                    }
                    let tag=scale(12.).min((right-x)*0.40);
                    text(&format!("{}",i+1),&small,rect(x+scale(2.),mid+1.,x+tag,height-scale(3.)),if first {p.on_pick}else{p.muted});
                    let mut utf8=[0u8;4];
                    text(ch.encode_utf8(&mut utf8),&glyph,rect(x+tag,mid,right-scale(2.),height-1.),if first {p.on_pick}else{p.ink});
                }
                if value.pages>1 {
                    let x=(width-pager/2.).round();
                    let y=((mid+height)/2.).round();
                    let muted=dimmed(p.muted,p.bg);
                    let arrow=|top:f32,down:bool,enabled:bool| {
                        brush.SetColor(&color(if enabled{p.muted}else{muted}));
                        for row in 0..3 {
                            let half=scale((if down{3-row}else{row+1}) as f32);
                            target.FillRectangle(&rect(x-half,top+scale(row as f32),x+half,top+scale((row+1) as f32)),&brush);
                        }
                    };
                    arrow(y-scale(6.),false,value.page>1);
                    arrow(y+scale(3.),true,value.page<value.pages);
                }
            }
            target.EndDraw(None,None)
        }
    }
}
