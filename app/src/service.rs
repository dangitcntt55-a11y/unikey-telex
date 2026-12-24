//! Installs the text service (UniKeyTSF.dll), selects it and leaves it.
//!
//! It is selected for the whole session, because Windows cannot do it for one program. So it is
//! selected while a program that uses it is active, and never while a game runs: Windows would
//! try to load the DLL there too.

use std::path::PathBuf;
use ukinstall::admin::{self, registered_dll, Place};
use ukinstall::{exe_path, user, DLL, TEST};
use windows::core::GUID;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Input::KeyboardAndMouse::HKL;
use windows::Win32::UI::TextServices::*;

const CLASS: GUID = GUID::from_u128(ukcore::SERVICE_CLASS);
const PROFILE: GUID = GUID::from_u128(ukcore::SERVICE_PROFILE);
/// The layout must give plain letters.
const ENGLISH: u16 = 0x0409;

/// Command lines of the part that needs an administrator.
pub const INSTALL: &str = "--cai-tsf";
pub const REMOVE: &str = "--go-tsf";

//------------------------------------------------------------------------------
pub struct Switcher {
    _thread: Option<ITfThreadMgr>,
    profiles: Option<ITfInputProcessorProfileMgr>,
}

impl Switcher {
    pub fn new() -> Switcher {
        unsafe {
            // Without a thread manager, GetActiveProfile does not follow what the user selects
            let thread: Option<ITfThreadMgr> = CoCreateInstance(&CLSID_TF_ThreadMgr, None, CLSCTX_INPROC_SERVER).ok();
            if let Some(t) = &thread {
                let _ = t.Activate();
            }
            let profiles = CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER).ok();
            Switcher { _thread: thread, profiles }
        }
    }

    fn active(&self) -> Option<TF_INPUTPROCESSORPROFILE> {
        let mut p = TF_INPUTPROCESSORPROFILE::default();
        unsafe { self.profiles.as_ref()?.GetActiveProfile(&GUID_TFCAT_TIP_KEYBOARD, &mut p).ok()? };
        Some(p)
    }

    pub fn is_on(&self) -> bool {
        self.active().is_some_and(|p| p.clsid == CLASS)
    }

    /// Only from the English keyboard: another one was selected by the user. Returns false if
    /// the service is not selected now.
    pub fn on(&self) -> bool {
        let (Some(p), Some(profiles)) = (self.active(), &self.profiles) else { return false };
        if p.clsid == CLASS || TEST {
            return true;
        }
        p.dwProfileType == TF_PROFILETYPE_KEYBOARDLAYOUT
            && p.langid == ENGLISH
            && unsafe {
                profiles.ActivateProfile(
                    TF_PROFILETYPE_INPUTPROCESSOR, ENGLISH, &CLASS, &PROFILE, HKL::default(), TF_IPPMF_FORSESSION,
                )
            }
            .is_ok()
    }

    /// Neither the service nor the English keyboard: `on` leaves it alone.
    pub fn is_foreign(&self) -> bool {
        !TEST && self.active().is_some_and(|p| {
            p.clsid != CLASS && !(p.dwProfileType == TF_PROFILETYPE_KEYBOARDLAYOUT && p.langid == ENGLISH)
        })
    }

    pub fn off(&self) {
        let (Some(p), Some(profiles)) = (self.active(), &self.profiles) else { return };
        if p.clsid == CLASS {
            let kind = TF_PROFILETYPE_INPUTPROCESSOR;
            let _ = unsafe {
                profiles.DeactivateProfile(kind, p.langid, &CLASS, &PROFILE, HKL::default(), TF_IPPMF_FORSESSION)
            };
        }
    }
}

//------------------------------------------------------------------------------
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum State {
    Missing,
    /// Not the same as the file next to this program
    Different,
    Ready,
}

/// Quick: asked again and again.
pub fn is_installed() -> bool {
    registered_dll().is_some_and(|p| p.exists())
}

pub fn new_dll() -> PathBuf {
    exe_path().with_file_name(DLL)
}

pub fn state() -> State {
    let Some(installed) = registered_dll().and_then(|p| std::fs::read(p).ok()) else { return State::Missing };
    match std::fs::read(new_dll()) {
        Ok(new) if new != installed => State::Different,
        _ => State::Ready,
    }
}

pub fn install_as_admin() -> bool {
    Place::get().is_some_and(|p| admin::install_service(&p, &new_dll()).is_ok())
}

pub fn remove_as_admin() -> bool {
    Place::get().is_some_and(|p| admin::remove_service(&p).is_ok())
}

/// To be called in a thread of its own.
pub fn install() -> bool {
    user::as_admin(INSTALL) && user::add_keyboard()
}

pub fn remove() -> bool {
    user::remove_keyboard();
    let ok = user::as_admin(REMOVE);
    if !ok {
        user::add_keyboard();
    }
    ok
}
