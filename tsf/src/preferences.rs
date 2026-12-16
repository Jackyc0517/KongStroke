use std::{ffi::c_void, ptr::null_mut};
use windows::core::{PCWSTR, w};

#[cfg(feature = "trial")]
pub(crate) const PREFERENCES: PCWSTR = w!(r"Software\HKStrokeTrial");
#[cfg(not(feature = "trial"))]
pub(crate) const PREFERENCES: PCWSTR = w!(r"Software\HKStrokeSandboxTest");

#[link(name = "advapi32")]
unsafe extern "system" {
    fn RegGetValueW(
        key: isize,
        sub: PCWSTR,
        name: PCWSTR,
        flags: u32,
        kind: *mut u32,
        data: *mut c_void,
        bytes: *mut u32,
    ) -> i32;
}

pub(crate) fn read_user_dword(path: PCWSTR, name: PCWSTR) -> Result<u32, i32> {
    let (mut value, mut size) = (0u32, 4u32);
    let rc = unsafe {
        RegGetValueW(
            0x80000001u32 as i32 as isize,
            path,
            name,
            0x10,
            null_mut(),
            (&mut value as *mut u32).cast(),
            &mut size,
        )
    };
    if rc != 0 {
        Err(rc)
    } else if size != 4 {
        Err(13)
    } else {
        Ok(value)
    }
}

pub(crate) fn read_mode_shortcut() -> Result<u32, i32> {
    read_user_dword(PREFERENCES, w!("ModeShortcut"))
}
