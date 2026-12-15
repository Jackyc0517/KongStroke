use std::{ffi::{OsStr, OsString}, os::windows::ffi::OsStringExt, path::Path, process::Command};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize};
use windows::Win32::UI::TextServices::*;
use windows::core::{GUID, IUnknown, Interface};

type AppResult<T> = Result<T, Box<dyn std::error::Error>>;
const CLSID: GUID = GUID::from_u128(0xf3239785_b896_4dfa_b103_1c539e71d0be);
const PROFILE: GUID = GUID::from_u128(0xbfb4c992_8496_45bb_a83b_98a99493f813);
const LANG: u16 = 0x0404;
const COM_KEY: &str = r"HKLM\SOFTWARE\Classes\CLSID\{F3239785-B896-4DFA-B103-1C539E71D0BE}";
const COM_SERVER: &str = r"HKLM\SOFTWARE\Classes\CLSID\{F3239785-B896-4DFA-B103-1C539E71D0BE}\InprocServer32";
const DLL: &str = "hk_stroke_tsf.dll";
const TIP_KEYS: [&str; 2] = [
    r"HKLM\SOFTWARE\Microsoft\CTF\TIP\{F3239785-B896-4DFA-B103-1C539E71D0BE}",
    r"HKCU\SOFTWARE\Microsoft\CTF\TIP\{F3239785-B896-4DFA-B103-1C539E71D0BE}",
];

#[link(name = "advapi32")]
unsafe extern "system" { fn GetUserNameW(buffer: *mut u16, size: *mut u32) -> i32; }

fn sandbox_account(account: &OsStr) -> bool { account == OsStr::new("WDAGUtilityAccount") }

fn actual_account() -> AppResult<OsString> {
    let mut buffer = [0u16; 257];
    let mut count = buffer.len() as u32;
    if unsafe { GetUserNameW(buffer.as_mut_ptr(), &mut count) } == 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    Ok(OsString::from_wide(&buffer[..count.saturating_sub(1) as usize]))
}

struct Apartment;
impl Drop for Apartment { fn drop(&mut self) { unsafe { CoUninitialize(); } } }

struct Setup {
    profile: ITfInputProcessorProfileMgr,
    legacy: ITfInputProcessorProfiles,
    categories: ITfCategoryMgr,
    reg: std::path::PathBuf,
}

impl Setup {
    fn open() -> AppResult<Self> {
        let (legacy, categories): (ITfInputProcessorProfiles, ITfCategoryMgr) = unsafe {
            (CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None::<&IUnknown>, CLSCTX_INPROC_SERVER)?,
             CoCreateInstance(&CLSID_TF_CategoryMgr, None::<&IUnknown>, CLSCTX_INPROC_SERVER)?)
        };
        let profile = legacy.cast()?;
        let root = std::env::var_os("SystemRoot").ok_or("SystemRoot is not set")?;
        let reg = Path::new(&root).join(r"System32\reg.exe");
        Ok(Self { profile, legacy, categories, reg })
    }

    fn reg(&self, args: &[&OsStr]) -> AppResult<std::process::Output> {
        Ok(Command::new(&self.reg).args(args).arg("/reg:64").output()?)
    }

    fn reg_words(&self, args: &[&str]) -> AppResult<std::process::Output> {
        self.reg(&args.iter().map(OsStr::new).collect::<Vec<_>>())
    }

    fn reg_required(&self, args: &[&OsStr]) -> AppResult<()> {
        let out = self.reg(args)?;
        if !out.status.success() { return Err(format!("reg.exe {:?} failed ({})", args, out.status).into()); }
        Ok(())
    }

    fn com_present(&self) -> AppResult<bool> { Ok(self.reg_words(&["query", COM_KEY])?.status.success()) }

    fn profile_present(&self) -> bool {
        let mut report = TF_INPUTPROCESSORPROFILE::default();
        unsafe { self.profile.GetProfile(TF_PROFILETYPE_INPUTPROCESSOR, LANG, &CLSID, &PROFILE, Default::default(), &mut report) }.is_ok()
            && report.clsid == CLSID && report.guidProfile == PROFILE
    }

    fn status(&self) -> AppResult<(bool, bool)> {
        let com = self.com_present()?;
        let profile = self.profile_present();
        let enabled = profile && unsafe { self.legacy.IsEnabledLanguageProfile(&CLSID, LANG, &PROFILE) }?.as_bool();
        println!("sandbox_readback: com={com} profile={profile} enabled={enabled}");
        Ok((com, profile))
    }

    fn register(&self, dll: &Path) -> AppResult<()> {
        if !dll.is_file() || dll.file_name() != Some(OsStr::new(DLL)) { return Err("Expected companion DLL in the Sandbox local folder".into()); }
        if self.com_present()? || self.profile_present() { return Err("Already registered or a prior test left entries; run unregister first".into()); }
        let r = (|| -> AppResult<()> {
            let mut argv: Vec<&OsStr> = ["add", COM_SERVER, "/ve", "/t", "REG_SZ", "/d"].iter().map(OsStr::new).collect();
            argv.extend([dll.as_os_str(), OsStr::new("/f")]);
            self.reg_required(&argv)?;
            self.reg_required(&["add", COM_SERVER, "/v", "ThreadingModel", "/t", "REG_SZ", "/d", "Apartment", "/f"].map(OsStr::new))?;
            let title: Vec<u16> = "香港筆劃（Sandbox 測試）".encode_utf16().collect();
            unsafe {
                self.profile.RegisterProfile(&CLSID, LANG, &PROFILE, &title, &[], 0, Default::default(), 0, false, 0)?;
                self.categories.RegisterCategory(&CLSID, &GUID_TFCAT_TIP_KEYBOARD, &CLSID)?;
                self.legacy.EnableLanguageProfile(&CLSID, LANG, &PROFILE, true)?;
            }
            Ok(())
        })();
        if let Err(error) = r {
            if let Err(cleanup) = self.unregister() { eprintln!("Rollback not fully verified: {cleanup}"); }
            return Err(error);
        }
        Ok(())
    }

    fn unregister(&self) -> AppResult<()> {
        let mut errors = Vec::new();
        if self.profile_present() {
            if let Err(e) = unsafe { self.legacy.EnableLanguageProfile(&CLSID, LANG, &PROFILE, false) } { errors.push(format!("disable: {e}")); }
            if let Err(e) = unsafe { self.profile.UnregisterProfile(&CLSID, LANG, &PROFILE, 0) } { errors.push(format!("profile: {e}")); }
        }
        if let Err(e) = unsafe { self.categories.UnregisterCategory(&CLSID, &GUID_TFCAT_TIP_KEYBOARD, &CLSID) } { errors.push(format!("category: {e}")); }
        if self.reg_words(&["query", TIP_KEYS[0]])?.status.success() {
            if let Err(e) = unsafe { self.legacy.Unregister(&CLSID) } { errors.push(format!("service: {e}")); }
        }
        // Some builds retain a TIP root or a per-user entry after native Unregister.
        // The account guard has already run; only our exact CLSID keys may be removed.
        for key in [COM_KEY, TIP_KEYS[0], TIP_KEYS[1]] {
            if self.reg_words(&["query", key])?.status.success() {
                if let Err(e) = self.reg_required(&["delete", key, "/f"].map(OsStr::new)) { errors.push(format!("{key}: {e}")); }
            }
            if self.reg_words(&["query", key])?.status.success() { return Err(format!("Still registered: {key}: {}", errors.join("; ")).into()); }
        }
        if self.profile_present() { return Err(format!("TSF profile still present: {}", errors.join("; ")).into()); }
        Ok(())
    }
}

fn run() -> AppResult<()> {
    let account = actual_account()?;
    if !sandbox_account(&account) { return Err("Sandbox-only: refused before opening COM or touching the registry".into()); }
    let mut args = std::env::args_os().skip(1);
    let action = args.next().ok_or("usage: sandbox-setup <register|status|unregister>")?;
    if args.next().is_some() { return Err("unexpected argument".into()); }
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?; }
    let _apartment = Apartment;
    let setup = Setup::open()?;
    match action.to_str() {
        Some("register") => setup.register(&std::env::current_exe()?.with_file_name(DLL))?,
        Some("unregister") => setup.unregister()?,
        Some("status") => (),
        _ => return Err("usage: sandbox-setup <register|status|unregister>".into()),
    }
    setup.status()?;
    Ok(())
}

fn main() {
    // No registry or Windows TSF interaction occurs before the actual account check.
    if let Err(e) = run() { eprintln!("{e}"); std::process::exit(1); }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_real_host_accounts() {
        for name in ["SomeUser", "Administrator", "WDAGUtilityAccount-other", ""] {
            assert!(!sandbox_account(OsStr::new(name)));
        }
        assert!(sandbox_account(OsStr::new("WDAGUtilityAccount")));
    }
}