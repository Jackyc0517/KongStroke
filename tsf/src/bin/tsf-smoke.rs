use std::{ffi::c_void, os::windows::ffi::OsStrExt, ptr::null_mut};
use windows::Win32::Foundation::{CLASS_E_CLASSNOTAVAILABLE, FreeLibrary, E_NOINTERFACE, E_POINTER, HMODULE, S_FALSE, S_OK};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize, IClassFactory};
use windows::Win32::System::LibraryLoader::{FindResourceW,GetProcAddress, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows::Win32::UI::TextServices::{CLSID_TF_ThreadMgr, ITfClientId, ITfFunctionProvider, ITfKeyEventSink, ITfTextInputProcessor, ITfTextInputProcessorEx, ITfThreadMgr, ITfThreadMgrEx, TF_TMAE_NOACTIVATEKEYBOARDLAYOUT, TF_TMAE_NOACTIVATETIP, TF_TMAE_UIELEMENTENABLEDONLY, TF_TMF_UIELEMENTENABLEDONLY};
use windows::core::{GUID, HRESULT, IUnknown, Interface, PCSTR, PCWSTR};

const CLSID_HK_STROKE: GUID = GUID::from_u128(0xf3239785_b896_4dfa_b103_1c539e71d0be);
#[path="../trial_identity.rs"]
mod trial_identity;
const UNKNOWN_ID: GUID = GUID::from_u128(0xbfb4c992_8496_45bb_a83b_98a99493f813);
type GetFactory = unsafe extern "system" fn(*const GUID, *const GUID, *mut *mut c_void) -> HRESULT;
type CanUnload = unsafe extern "system" fn() -> HRESULT;

struct Module(HMODULE);
impl Drop for Module {
    fn drop(&mut self) { unsafe { let _ = FreeLibrary(self.0); } }
}
struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) { unsafe { CoUninitialize(); } }
}

fn run() -> windows::core::Result<()> {
    let mut args = std::env::args_os().skip(1);
    let path = args.next().expect("usage: tsf-smoke <local DLL> [--trial-search]");
    let trial = match args.next() {
        Some(flag) if flag == "--trial-search" => true,
        None => false,
        _ => panic!("usage: tsf-smoke <local DLL> [--trial-search]"),
    };
    assert!(args.next().is_none());
    let clsid = if trial { trial_identity::CLSID } else { CLSID_HK_STROKE };
    let path = std::fs::canonicalize(path).expect("absolute path to the new test DLL");
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let _apartment = Apartment;
        let dll = Module(LoadLibraryExW(PCWSTR(wide.as_ptr()), None, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32)?);
        if trial {
            assert!(!FindResourceW(Some(dll.0),PCWSTR(1usize as *const u16),PCWSTR(14usize as *const u16)).is_invalid(),"Missing fixed brand RT_GROUP_ICON #1 in the TSF DLL");
        }
        let factory: GetFactory = std::mem::transmute(GetProcAddress(dll.0, PCSTR(c"DllGetClassObject".as_ptr().cast())).expect("DllGetClassObject export"));
        let can_unload: CanUnload = std::mem::transmute(GetProcAddress(dll.0, PCSTR(c"DllCanUnloadNow".as_ptr().cast())).expect("DllCanUnloadNow export"));
        assert_eq!(can_unload(), S_OK);
        let mut output = null_mut();
        assert_eq!(factory(&UNKNOWN_ID, &IClassFactory::IID, &mut output), CLASS_E_CLASSNOTAVAILABLE);
        assert!(output.is_null());
        factory(&clsid, &IClassFactory::IID, &mut output).ok()?;
        assert!(!output.is_null());
        assert_eq!(can_unload(), S_FALSE);
        let class = IClassFactory::from_raw(output);
        let _keep_module = &dll;
        assert_eq!(factory(&clsid, &UNKNOWN_ID, &mut output), E_NOINTERFACE);
        assert!(output.is_null());
        assert_eq!(factory(&clsid, &IClassFactory::IID, null_mut()), E_POINTER);
        let service: ITfTextInputProcessor = class.CreateInstance(None::<&IUnknown>)?;
        let sink: ITfKeyEventSink = service.cast()?;
        if trial {
            let _: ITfTextInputProcessorEx = service.cast()?;
            assert_eq!(service.cast::<ITfFunctionProvider>()?.GetType()?, clsid);
        }
        drop(class);
        assert_eq!(can_unload(), S_FALSE);
        let manager: ITfThreadMgr = CoCreateInstance(&CLSID_TF_ThreadMgr, None::<&IUnknown>, CLSCTX_INPROC_SERVER)?;
        let extended: ITfThreadMgrEx = manager.cast()?;
        let mut app_client = 0;
        let mode = if trial { TF_TMAE_UIELEMENTENABLEDONLY } else { 0 };
        extended.ActivateEx(&mut app_client, mode | TF_TMAE_NOACTIVATETIP | TF_TMAE_NOACTIVATEKEYBOARDLAYOUT)?;
        let actual_activation = (|| -> windows::core::Result<()> {
            let ids: ITfClientId = manager.cast()?;
            let tip_client = ids.GetClientId(&clsid)?;
            assert_ne!(tip_client, app_client);
            if trial { service.cast::<ITfTextInputProcessorEx>()?.ActivateEx(&manager, tip_client, TF_TMF_UIELEMENTENABLEDONLY)?; }
            else { service.Activate(&manager, tip_client)?; }
            service.Deactivate()
        })();
        if let Err(error) = &actual_activation {
            eprintln!("Private thread-manager activation: {error}");
        }
        manager.Deactivate()?;
        let activation_tested = match actual_activation {
            Ok(()) => true,
            Err(error) if error.code() == windows::Win32::Foundation::E_INVALIDARG => {
                eprintln!("SKIP registered activation: the unregistered private client was rejected: {error}");
                false
            }
            Err(error) => return Err(error),
        };
        drop(sink);
        drop(service);
        assert_eq!(can_unload(), S_OK);
        println!("PASS: absolute-path DLL load, COM factory/interface/lifetime, Windows thread manager. Registered activation verified: {activation_tested}. No registration was performed.");
    }
    Ok(())
}

fn main() -> windows::core::Result<()> { run() }
