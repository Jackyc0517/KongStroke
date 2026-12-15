//! Identify the editable document surface of Microsoft's packaged Notepad.
//! Never infer field safety from an HRESULT or from the process name alone.
use std::sync::OnceLock;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::{Input::KeyboardAndMouse::GetFocus, TextServices::ITfContext, WindowsAndMessaging::{GetClassNameW, GetParent, GetWindowLongW, GWL_STYLE, IsChild}};

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentPackageFamilyName(length: *mut u32, name: *mut u16) -> i32;
}
const FAMILY: &str = "Microsoft.WindowsNotepad_8wekyb3d8bbwe";
const EDIT: &str = "RichEditD2DPT";
const CONTAINER: &str = "NotepadTextBox";

fn exact_utf16(actual: &[u16], expected: &str) -> bool {
    actual.iter().copied().eq(expected.encode_utf16())
}

fn current_family_is_notepad() -> bool {
    static MATCH: OnceLock<bool> = OnceLock::new();
    *MATCH.get_or_init(|| {
        let mut name = [0u16; 80];
        let mut count = name.len() as u32;
        let ok = unsafe { GetCurrentPackageFamilyName(&mut count, name.as_mut_ptr()) == 0 };
        ok && name.get(..count as usize).and_then(|s| s.strip_suffix(&[0])).is_some_and(|s| exact_utf16(s, FAMILY))
    })
}

fn class_is(window: HWND, expected: &str) -> bool {
    let mut class = [0u16; 64];
    let count = unsafe { GetClassNameW(window, &mut class) };
    count > 0 && class.get(..count as usize).is_some_and(|s| exact_utf16(s, expected))
}

fn writable_body_style(style: u32) -> bool {
    const CHILD: u32 = 0x4000_0000;
    const DISABLED: u32 = 0x0800_0000;
    const MULTILINE: u32 = 0x0004;
    const PASSWORD: u32 = 0x0020;
    const READONLY: u32 = 0x0800;
    style & (CHILD | MULTILINE) == (CHILD | MULTILINE)
        && style & (DISABLED | PASSWORD | READONLY) == 0
}

pub(crate) fn is_focused_body(ctx: &ITfContext) -> bool {
    #[cfg(test)]
    if crate::test_host::NOTEPAD_CASE.get().0.is_some() { return crate::test_host::NOTEPAD_CASE.get().1; }
    if !current_family_is_notepad() { return false; }
    let edit = unsafe { GetFocus() };
    if edit.0.is_null() || !class_is(edit, EDIT) { return false; }
    let Ok(parent) = (unsafe { GetParent(edit) }) else { return false; };
    if !class_is(parent, CONTAINER) || !writable_body_style(unsafe { GetWindowLongW(edit, GWL_STYLE) } as u32) { return false; }
    let Ok(owner) = (unsafe { ctx.GetActiveView().and_then(|view| view.GetWnd()) }) else { return false; };
    // The TSF range must belong to the focused editor or one of its ancestors,
    // not a sibling control (such as Notepad's Find box).
    !owner.0.is_null() && (owner == edit || unsafe { IsChild(owner, edit) }.as_bool())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_editable_multiline_child_styles_are_accepted() {
        let actual = 0x5000_0104;
        assert!(writable_body_style(actual));
        for style in [actual | 0x20, actual | 0x800, actual | 0x0800_0000, actual & !4, actual & !0x4000_0000, 0] {
            assert!(!writable_body_style(style), "style {style:#010x}");
        }
    }
    #[test]
    fn package_family_requires_an_exact_match() {
        assert!(exact_utf16(&FAMILY.encode_utf16().collect::<Vec<_>>(), FAMILY));
        assert!(!exact_utf16(&"Other.Notepad_8wekyb3d8bbwe".encode_utf16().collect::<Vec<_>>(), FAMILY));
        assert!(!exact_utf16(&"Microsoft.WindowsNotepad_otherpub".encode_utf16().collect::<Vec<_>>(), FAMILY));
    }
}
