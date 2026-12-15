use std::{ffi::{OsStr}, path::Path, process::Command};
use windows::Win32::Foundation::{FreeLibrary,S_FALSE};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize};
use windows::Win32::System::LibraryLoader::{FindResourceW,LOAD_LIBRARY_AS_DATAFILE,LOAD_LIBRARY_AS_IMAGE_RESOURCE,LoadLibraryExW};
use windows::Win32::UI::TextServices::*;
use windows::core::{GUID, IUnknown, Interface, PCWSTR};
use std::os::windows::ffi::OsStrExt;

type AppResult<T> = Result<T, Box<dyn std::error::Error>>;
#[path="../trial_identity.rs"]
mod identity;
use identity::CLSID;
const PROFILE: GUID = GUID::from_u128(0xe9cfa3db_f866_45ac_9399_a5b67d38cec2);
const LANG: u16 = 0x0404;
const COM_KEY: &str = r"HKLM\SOFTWARE\Classes\CLSID\{2EDC4144-84A4-471B-AFB8-126EB0D4518B}";
const COM_SERVER: &str = r"HKLM\SOFTWARE\Classes\CLSID\{2EDC4144-84A4-471B-AFB8-126EB0D4518B}\InprocServer32";
const DLL: &str = "hk_stroke_tsf.dll";
const CATEGORIES: [GUID; 4] = [GUID_TFCAT_TIP_KEYBOARD, GUID_TFCAT_TIPCAP_UIELEMENTENABLED, GUID_TFCAT_TIPCAP_IMMERSIVESUPPORT, GUID_TFCAT_TIPCAP_SYSTRAYSUPPORT];
const TIP_KEYS: [&str; 2] = [
    r"HKLM\SOFTWARE\Microsoft\CTF\TIP\{2EDC4144-84A4-471B-AFB8-126EB0D4518B}",
    r"HKCU\SOFTWARE\Microsoft\CTF\TIP\{2EDC4144-84A4-471B-AFB8-126EB0D4518B}",
];

struct Apartment;
impl Drop for Apartment { fn drop(&mut self) { unsafe { CoUninitialize(); } } }

fn profile_icon_path(dll:&Path)->AppResult<Vec<u16>> {
    let mut path:Vec<u16>=dll.as_os_str().encode_wide().chain(Some(0)).collect();
    unsafe {
        let resource=LoadLibraryExW(PCWSTR(path.as_ptr()),None,LOAD_LIBRARY_AS_DATAFILE|LOAD_LIBRARY_AS_IMAGE_RESOURCE)?;
        let found=!FindResourceW(Some(resource),PCWSTR(1usize as *const u16),PCWSTR(14usize as *const u16)).is_invalid();
        FreeLibrary(resource)?;
        if !found {return Err("The TSF DLL does not contain the required brand icon group".into());}
    }
    path.pop();
    Ok(path)
}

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
        println!("trial_readback: com={com} profile={profile} enabled={enabled}");
        Ok((com, profile))
    }

    fn category_readback(&self) -> AppResult<()> {
        let list = unsafe { self.categories.EnumCategoriesInItem(&CLSID)? };
        let mut present = [false; CATEGORIES.len()];
        loop {
            let mut guid = [GUID::zeroed()];
            let hr = unsafe { list.Next(&mut guid, None) };
            if hr == S_FALSE { break; }
            hr.ok()?;
            if let Some(i) = CATEGORIES.iter().position(|category| *category == guid[0]) { present[i] = true; }
        }
        if !present.into_iter().all(|has| has) { return Err("TSF category readback missing keyboard, UI-element, immersive or system tray support".into()); }
        println!("trial_categories: keyboard=true ui_element=true immersive=true systray=true");
        Ok(())
    }

    fn register(&self, dll: &Path) -> AppResult<()> {
        if !dll.is_file() || dll.file_name() != Some(OsStr::new(DLL)) { return Err("Expected companion DLL in the installed application folder".into()); }
        if self.com_present()? || self.profile_present() { return Err("Already registered or a prior test left entries; run unregister first".into()); }
        // The shell gets the fixed branding from the first icon group in the TIP DLL.
        let icon=profile_icon_path(dll)?;
        let r = (|| -> AppResult<()> {
            let mut argv: Vec<&OsStr> = ["add", COM_SERVER, "/ve", "/t", "REG_SZ", "/d"].iter().map(OsStr::new).collect();
            argv.extend([dll.as_os_str(), OsStr::new("/f")]);
            self.reg_required(&argv)?;
            self.reg_required(&["add", COM_SERVER, "/v", "ThreadingModel", "/t", "REG_SZ", "/d", "Apartment", "/f"].map(OsStr::new))?;
            let title: Vec<u16> = "港筆".encode_utf16().collect();

            unsafe {
                self.profile.RegisterProfile(&CLSID, LANG, &PROFILE, &title, &icon, 0, Default::default(), 0, false, 0)?;
                for category in &CATEGORIES { self.categories.RegisterCategory(&CLSID, category, &CLSID)?; }
                self.legacy.EnableLanguageProfile(&CLSID, LANG, &PROFILE, true)?;
            }
            self.category_readback()?;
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
        for category in CATEGORIES.iter().rev() {
            if let Err(e) = unsafe { self.categories.UnregisterCategory(&CLSID, category, &CLSID) } { errors.push(format!("category {category:?}: {e}")); }
        }
        if self.reg_words(&["query", TIP_KEYS[0]])?.status.success() {
            if let Err(e) = unsafe { self.legacy.Unregister(&CLSID) } { errors.push(format!("service: {e}")); }
        }
        // Some builds retain a TIP root or a per-user entry after native Unregister.
        // Only the trial’s distinct CLSID keys are touched.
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
    let exe=std::env::current_exe()?;
    let root=std::env::var_os("ProgramFiles").ok_or("ProgramFiles not set")?;
    let install=Path::new(&root).join("HongKongStrokeTrial").canonicalize()?;
    if exe.canonicalize()?.parent()!=Some(install.as_path()) {return Err("Run only from the protected trial installation directory".into());}
    let mut args = std::env::args_os().skip(1);
    let action = args.next().ok_or("usage: trial-setup <register|status|unregister>")?;
    if args.next().is_some() { return Err("unexpected argument".into()); }
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?; }
    let _apartment = Apartment;
    let setup = Setup::open()?;
    match action.to_str() {
        Some("register") => setup.register(&std::env::current_exe()?.with_file_name(DLL))?,
        Some("unregister") => setup.unregister()?,
        Some("status") => (),
        _ => return Err("usage: trial-setup <register|status|unregister>".into()),
    }
    let (com,profile)=setup.status()?;
    if com && profile {
        setup.category_readback()?;
        let tip:ITfTextInputProcessor=unsafe {CoCreateInstance(&CLSID,None::<&IUnknown>,CLSCTX_INPROC_SERVER)}?;
        let _: ITfTextInputProcessorEx = tip.cast()?;
        let _: ITfFunctionProvider = tip.cast()?;
    }
    if (action=="unregister" && (com || profile)) || (action=="register" && !(com && profile)) {
        return Err("Registration readback disagrees with requested state".into());
    }
    Ok(())
}

fn main() {
    if let Err(e) = run() { eprintln!("{e}"); std::process::exit(1); }
}

