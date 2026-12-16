#![windows_subsystem = "windows"]
#![allow(non_snake_case)] // The Cargo target name is the installed executable name.

use std::ffi::OsString;

fn run(
    mut args: impl Iterator<Item = OsString>,
    open: impl FnOnce() -> bool,
    sync: impl FnOnce() -> bool,
) -> u8 {
    let success = match args.next() {
        None => open(),
        Some(arg) if arg == "--sync-shortcut" && args.next().is_none() => sync(),
        Some(_) => return 2,
    };
    u8::from(!success)
}

#[cfg(windows)]
#[path = "../preferences.rs"]
mod preferences;
#[cfg(windows)]
#[path = "../shortcut_wire.rs"]
mod shortcut_wire;

#[cfg(windows)]
mod native {
    use std::{
        io,
        os::windows::{ffi::OsStringExt, process::CommandExt},
        path::PathBuf,
        process::{Command, Stdio},
    };
    use windows::{
        Win32::{
            Foundation::E_FAIL,
            System::{Com::*, SystemInformation::GetSystemDirectoryW},
            UI::{
                TextServices::*,
                WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW},
            },
        },
        core::{Interface, Result, w},
    };

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    fn launch() -> io::Result<()> {
        let script = std::env::current_exe()?.with_file_name("Settings.ps1");
        if !script.is_file() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "Missing Settings.ps1",
            ));
        }

        let mut buffer = [0; 260];
        let len = unsafe { GetSystemDirectoryW(Some(&mut buffer)) } as usize;
        if len == 0 || len >= buffer.len() {
            return Err(io::Error::other(
                "Could not locate the Windows system directory",
            ));
        }
        let directory = PathBuf::from(std::ffi::OsString::from_wide(&buffer[..len]));
        if !directory.is_absolute() {
            return Err(io::Error::other(
                "Expected an absolute Windows system directory",
            ));
        }
        let powershell = directory.join(r"WindowsPowerShell\v1.0\powershell.exe");
        Command::new(powershell)
            .args(["-NoProfile", "-STA", "-ExecutionPolicy", "Bypass", "-File"])
            .arg(script)
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        Ok(())
    }

    pub(super) fn open() -> bool {
        if launch().is_ok() {
            return true;
        }
        unsafe {
            MessageBoxW(
                None,
                w!("未能開啟港筆設定。請確認 Settings.ps1 與 Windows PowerShell 可用。"),
                w!("港筆設定"),
                MB_OK | MB_ICONERROR,
            );
        }
        false
    }

    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            unsafe {
                CoUninitialize();
            }
        }
    }

    struct Active(ITfThreadMgr);
    impl Drop for Active {
        fn drop(&mut self) {
            let _ = unsafe { self.0.Deactivate() };
        }
    }

    pub(super) fn publish() -> Result<()> {
        // The registry is read, never changed. Absent or invalid choices publish Off.
        let choice = crate::preferences::read_mode_shortcut()
            .ok()
            .filter(|n| *n <= 3)
            .unwrap_or_default();
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        }
        let _apartment = Apartment;
        let manager: ITfThreadMgr =
            unsafe { CoCreateInstance(&CLSID_TF_ThreadMgr, None, CLSCTX_INPROC_SERVER)? };
        let extended: ITfThreadMgrEx = manager.cast()?;
        let mut tid = 0;
        unsafe {
            extended.ActivateEx(&mut tid, TF_TMAE_NOACTIVATETIP)?;
        }
        let active = Active(manager);
        use crate::shortcut_wire::{SHARED_MODE, decode, encode};
        let slot = unsafe {
            active
                .0
                .GetGlobalCompartment()?
                .GetCompartment(&SHARED_MODE)?
        };
        unsafe {
            slot.SetValue(tid, &encode(choice))?;
        }
        if decode(unsafe { slot.GetValue()? })? != Some(choice) {
            return Err(E_FAIL.into());
        }
        Ok(())
    }
}

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    run(std::env::args_os().skip(1), native::open, || {
        native::publish().is_ok()
    })
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_args_open_only_the_gui_and_report_launch_errors() {
        assert_eq!(run(std::iter::empty(), || true, || panic!("sync")), 0);
        assert_eq!(run(std::iter::empty(), || false, || panic!("sync")), 1);
    }

    #[test]
    fn exact_sync_switch_only_syncs_and_reports_errors() {
        for (success, code) in [(true, 0), (false, 1)] {
            assert_eq!(
                run(
                    ["--sync-shortcut".into()].into_iter(),
                    || panic!("GUI"),
                    || success
                ),
                code
            );
        }
    }

    #[test]
    fn extra_arguments_and_paths_never_launch_or_sync() {
        for args in [
            vec!["Settings.ps1"],
            vec!["--sync-shortcut", "1"],
            vec!["--SYNC-SHORTCUT"],
            vec![""],
        ] {
            assert_eq!(
                run(
                    args.into_iter().map(OsString::from),
                    || panic!("GUI"),
                    || panic!("sync")
                ),
                2
            );
        }
    }
}
