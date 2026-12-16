use std::{
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
    sync::OnceLock,
};
use windows::{
    Win32::{
        System::SystemInformation::GetSystemWindowsDirectoryW,
        UI::TextServices::{ITfCompartmentMgr, ITfThreadMgr},
    },
    core::GUID,
};

const SEARCH_EXE: &str = r"SystemApps\MicrosoftWindows.Client.CBS_cw5n1h2txyewy\SearchHost.exe";

fn is_exact(exe: &Path, windows: &Path) -> bool {
    windows.is_absolute()
        && exe
            .as_os_str()
            .eq_ignore_ascii_case(windows.join(SEARCH_EXE).as_os_str())
}

pub(crate) fn is_search_host() -> bool {
    static IS_SEARCH: OnceLock<bool> = OnceLock::new();
    *IS_SEARCH.get_or_init(|| {
        let mut root = [0; 260];
        let len = unsafe { GetSystemWindowsDirectoryW(Some(&mut root)) } as usize;
        if len == 0 || len >= root.len() {
            return false;
        }
        let root = PathBuf::from(std::ffi::OsString::from_wide(&root[..len]));
        std::env::current_exe().is_ok_and(|exe| is_exact(&exe, &root))
    })
}

#[derive(Clone)]
pub(crate) struct SearchShortcut {
    compartments: ITfCompartmentMgr,
    id: GUID,
}

impl SearchShortcut {
    pub(crate) fn attach(
        manager: &ITfThreadMgr,
        id: GUID,
        search: bool,
        secure: bool,
    ) -> Option<Self> {
        if !search || secure {
            return None;
        }
        let compartments = unsafe { manager.GetGlobalCompartment().ok()? };
        Some(Self { compartments, id })
    }

    pub(crate) fn read(&self) -> Option<u32> {
        let slot = unsafe { self.compartments.GetCompartment(&self.id).ok()? };
        let value = unsafe { slot.GetValue().ok()? };
        crate::shortcut_wire::decode(value).ok().flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_exact_system_search_executable_matches() {
        let root = Path::new(r"C:\Windows");
        assert!(is_exact(
            Path::new(
                r"C:\WINDOWS\SystemApps\MicrosoftWindows.Client.CBS_cw5n1h2txyewy\SearchHost.exe"
            ),
            root
        ));
        assert!(!is_exact(
            Path::new(r"C:\Users\Someone\SearchHost.exe"),
            root
        ));
        assert!(!is_exact(
            Path::new(
                r"C:\Windows\SystemApps\MicrosoftWindows.Client.CBS_cw5n1h2txyewy\SearchHost.exe.old"
            ),
            root
        ));
        assert!(!is_exact(Path::new(SEARCH_EXE), Path::new("")));
    }
}
