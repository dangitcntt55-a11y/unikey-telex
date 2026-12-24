//! Adds the text service to Windows, and removes it. Needs an administrator.

use crate::{dll_path, CLASS, PROFILE};
use windows::core::{w, Result, GUID, HSTRING, PCWSTR};
use windows::Win32::Foundation::E_FAIL;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::Registry::{RegDeleteTreeW, RegSetKeyValueW, HKEY_LOCAL_MACHINE, REG_SZ};
use windows::Win32::UI::TextServices::*;

/// Offered with the English and Vietnamese keyboards.
const LANGUAGES: [u16; 2] = [0x0409, 0x042A];
const NAME: &str = "UniKey Telex (TSF)";
const OLD_CLASS: GUID = GUID::from_u128(ukcore::OLD_SERVICE_CLASS);
const OLD_PROFILE: GUID = GUID::from_u128(ukcore::OLD_SERVICE_PROFILE);
const CATEGORIES: [GUID; 4] = [
    GUID_TFCAT_TIP_KEYBOARD,
    GUID_TFCAT_DISPLAYATTRIBUTEPROVIDER,
    GUID_TFCAT_TIPCAP_IMMERSIVESUPPORT,
    GUID_TFCAT_TIPCAP_SYSTRAYSUPPORT,
];

struct Com(bool);

impl Com {
    fn init() -> Com {
        Com(unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok())
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

fn class_key(class: &GUID, sub: &str) -> HSTRING {
    HSTRING::from(format!("Software\\Classes\\CLSID\\{{{class:?}}}{sub}"))
}

fn set(key: &HSTRING, name: PCWSTR, value: &str) -> Result<()> {
    let wide: Vec<u16> = value.encode_utf16().chain([0]).collect();
    unsafe { RegSetKeyValueW(HKEY_LOCAL_MACHINE, key, name, REG_SZ.0, Some(wide.as_ptr().cast()), 2 * wide.len() as u32).ok() }
}

fn try_register() -> Result<()> {
    let path = dll_path().ok_or(E_FAIL)?;
    set(&class_key(&CLASS, ""), PCWSTR::null(), NAME)?;
    let server = class_key(&CLASS, "\\InprocServer32");
    set(&server, PCWSTR::null(), &String::from_utf16_lossy(&path))?;
    set(&server, w!("ThreadingModel"), "Apartment")?;
    let name: Vec<u16> = NAME.encode_utf16().collect();
    unsafe {
        let profiles: ITfInputProcessorProfileMgr = CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER)?;
        for lang in LANGUAGES {
            profiles.RegisterProfile(&CLASS, lang, &PROFILE, &name, &path, 0, Default::default(), 0, false, 0)?;
        }
        let categories: ITfCategoryMgr = CoCreateInstance(&CLSID_TF_CategoryMgr, None, CLSCTX_INPROC_SERVER)?;
        for c in &CATEGORIES {
            categories.RegisterCategory(&CLASS, c, &CLASS)?;
        }
    }
    Ok(())
}

pub fn register() -> Result<()> {
    let _com = Com::init();
    remove(&OLD_CLASS, &OLD_PROFILE);
    let r = try_register();
    if r.is_err() {
        remove(&CLASS, &PROFILE);
    }
    r
}

pub fn unregister() -> Result<()> {
    let _com = Com::init();
    remove(&OLD_CLASS, &OLD_PROFILE);
    remove(&CLASS, &PROFILE);
    Ok(())
}

/// Removes everything that is there, even if a part is missing.
fn remove(class: &GUID, profile: &GUID) {
    unsafe {
        if let Ok(m) = CoCreateInstance::<_, ITfCategoryMgr>(&CLSID_TF_CategoryMgr, None, CLSCTX_INPROC_SERVER) {
            for c in &CATEGORIES {
                let _ = m.UnregisterCategory(class, c, class);
            }
        }
        if let Ok(m) = CoCreateInstance::<_, ITfInputProcessorProfileMgr>(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER) {
            for lang in LANGUAGES {
                let _ = m.UnregisterProfile(class, lang, profile, 0);
            }
        }
        if let Ok(p) = CoCreateInstance::<_, ITfInputProcessorProfiles>(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER) {
            let _ = p.Unregister(class);
        }
        let _ = RegDeleteTreeW(HKEY_LOCAL_MACHINE, &class_key(class, ""));
    }
}
