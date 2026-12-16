use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicUsize, Ordering};
use windows::Win32::Foundation::{CLASS_E_CLASSNOTAVAILABLE, CLASS_E_NOAGGREGATION, E_POINTER, E_UNEXPECTED, S_FALSE, S_OK};
use windows::Win32::System::Com::{IClassFactory, IClassFactory_Impl};
use windows::Win32::UI::TextServices::ITfTextInputProcessor;
use windows::core::{BOOL, GUID, HRESULT, IUnknown, Interface, Ref, Result, implement};

mod candidate_ui;
mod draft;
mod input_mode;
mod learning;
mod mode_button;
mod notepad;
mod popup;
mod preferences;
mod search;
mod search_shortcut;
mod service;
mod shortcut_policy;
mod shortcut_wire;
mod state;
#[cfg(test)]
mod test_host;

#[cfg(feature="trial")]
mod trial_identity;
#[cfg(feature="trial")]
use trial_identity::CLSID as CLSID_HK_STROKE;
#[cfg(not(feature="trial"))]
const CLSID_HK_STROKE: GUID = GUID::from_u128(0xf3239785_b896_4dfa_b103_1c539e71d0be);
static OBJECTS: AtomicUsize = AtomicUsize::new(0);
static LOCKS: AtomicUsize = AtomicUsize::new(0);

struct ModuleLease;
impl ModuleLease {
    fn new() -> Self { OBJECTS.fetch_add(1, Ordering::Relaxed); Self }
}
impl Drop for ModuleLease {
    fn drop(&mut self) { OBJECTS.fetch_sub(1, Ordering::Release); }
}

#[implement(IClassFactory)]
struct Factory { _lease: ModuleLease }

impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(&self, outer: Ref<IUnknown>, iid: *const GUID, out: *mut *mut c_void) -> Result<()> {
        if out.is_null() || iid.is_null() { return Err(E_POINTER.into()); }
        unsafe { out.write(null_mut()); }
        if outer.as_ref().is_some() { return Err(CLASS_E_NOAGGREGATION.into()); }
        let service: ITfTextInputProcessor = service::TextService::new().into();
        unsafe { service.query(iid, out).ok() }
    }

    fn LockServer(&self, lock: BOOL) -> Result<()> {
        if lock.as_bool() { LOCKS.fetch_add(1, Ordering::Relaxed); }
        else {
            LOCKS.try_update(Ordering::AcqRel, Ordering::Acquire, |n| n.checked_sub(1))
                .map_err(|_| windows::core::Error::from(E_UNEXPECTED))?;
        }
        Ok(())
    }
}

/// # Safety
/// COM supplies readable GUID pointers and storage for one interface pointer.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn DllGetClassObject(clsid: *const GUID, iid: *const GUID, out: *mut *mut c_void) -> HRESULT {
    if out.is_null() { return E_POINTER; }
    unsafe { out.write(null_mut()); }
    if clsid.is_null() || iid.is_null() { return E_POINTER; }
    if unsafe { *clsid } != CLSID_HK_STROKE { return CLASS_E_CLASSNOTAVAILABLE; }
    let class: IClassFactory = Factory { _lease: ModuleLease::new() }.into();
    unsafe { class.query(iid, out) }
}

#[unsafe(no_mangle)]
pub extern "system" fn DllCanUnloadNow() -> HRESULT {
    if OBJECTS.load(Ordering::Acquire) == 0 && LOCKS.load(Ordering::Acquire) == 0 { S_OK } else { S_FALSE }
}