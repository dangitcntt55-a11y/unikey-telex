//! UniKey as a text service (TSF).
//!
//! UniKey - Vietnamese Keyboard for Windows
//! Copyright (C) 1998-2002 Pham Kim Long
//! Copyright (C) 2026 dangitcntt55-a11y (rewritten in Rust)
//!
//! This program is free software; you can redistribute it and/or modify it under the terms
//! of the GNU General Public License as published by the Free Software Foundation; either
//! version 2 of the License, or (at your option) any later version. It is distributed in the
//! hope that it will be useful, but WITHOUT ANY WARRANTY. See the GNU General Public License
//! for more details.
//!
//! The hook deletes letters with Backspace and types others, which goes wrong when the program
//! does something else with the Backspace ("eê"). Here the word being typed is a composition:
//! its text is replaced in the program directly.
//!
//! A text service is a DLL that Windows loads into the programs. This one refuses to be loaded
//! into games, and it does nothing unless UniKeyGame is running and gives it the keys
//! (ukcore::link).

#![allow(non_snake_case)]

mod attribute;
mod register;
mod tip;

use std::ffi::c_void;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicI32, AtomicIsize, Ordering::SeqCst};
use windows::core::{implement, IUnknown, Interface, Ref, BOOL, GUID, HRESULT, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::{GetFileAttributesW, INVALID_FILE_ATTRIBUTES};
use windows::Win32::System::Com::{IClassFactory, IClassFactory_Impl};
use windows::Win32::System::LibraryLoader::{DisableThreadLibraryCalls, GetModuleFileNameW};
use windows::Win32::System::SystemServices::{DLL_PROCESS_ATTACH, DLL_PROCESS_DETACH};

pub(crate) const CLASS: GUID = GUID::from_u128(ukcore::SERVICE_CLASS);
pub(crate) const PROFILE: GUID = GUID::from_u128(ukcore::SERVICE_PROFILE);

static INSTANCE: AtomicIsize = AtomicIsize::new(0);
static OBJECTS: AtomicI32 = AtomicI32::new(0);

/// Every object contains one: the DLL must not be unloaded while they exist.
pub(crate) struct Alive;

impl Alive {
    pub(crate) fn new() -> Alive {
        OBJECTS.fetch_add(1, SeqCst);
        Alive
    }
}

impl Drop for Alive {
    fn drop(&mut self) {
        OBJECTS.fetch_sub(1, SeqCst);
    }
}

/// This code runs inside other programs: a mistake here must never end them. The call fails
/// instead, and the key goes to the program.
pub(crate) fn guard<T>(f: impl FnOnce() -> windows::core::Result<T>) -> windows::core::Result<T> {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or_else(|_| Err(E_UNEXPECTED.into()))
}

fn code(r: windows::core::Result<()>) -> HRESULT {
    r.map_or_else(|e| e.code(), |()| S_OK)
}

pub(crate) fn module_path(module: isize) -> Option<Vec<u16>> {
    let mut path = vec![0u16; 1024];
    let module = (module != 0).then_some(HMODULE(module as *mut c_void));
    let len = unsafe { GetModuleFileNameW(module, &mut path) } as usize;
    path.truncate(len);
    (len > 0 && len < 1024).then_some(path)
}

pub(crate) fn dll_path() -> Option<Vec<u16>> {
    module_path(INSTANCE.load(SeqCst))
}

//------------------------------------------------------------------------------
#[implement(IClassFactory)]
struct Factory(Alive);

impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(&self, outer: Ref<IUnknown>, iid: *const GUID, out: *mut *mut c_void) -> windows::core::Result<()> {
        guard(|| {
            unsafe { *out = std::ptr::null_mut() };
            if !outer.is_null() {
                return Err(CLASS_E_NOAGGREGATION.into());
            }
            let tip: IUnknown = tip::Tip::new().into();
            unsafe { tip.query(iid, out).ok() }
        })
    }

    fn LockServer(&self, lock: BOOL) -> windows::core::Result<()> {
        OBJECTS.fetch_add(if lock.as_bool() { 1 } else { -1 }, SeqCst);
        Ok(())
    }
}

/// # Safety
/// Called by COM.
#[no_mangle]
pub unsafe extern "system" fn DllGetClassObject(class: *const GUID, iid: *const GUID, out: *mut *mut c_void) -> HRESULT {
    code(guard(|| {
        *out = std::ptr::null_mut();
        if *class != CLASS {
            return Err(CLASS_E_CLASSNOTAVAILABLE.into());
        }
        let factory: IUnknown = Factory(Alive::new()).into();
        factory.query(iid, out).ok()
    }))
}

#[no_mangle]
pub extern "system" fn DllCanUnloadNow() -> HRESULT {
    if OBJECTS.load(SeqCst) == 0 { S_OK } else { S_FALSE }
}

#[no_mangle]
pub extern "system" fn DllRegisterServer() -> HRESULT {
    code(guard(register::register))
}

#[no_mangle]
pub extern "system" fn DllUnregisterServer() -> HRESULT {
    code(guard(register::unregister))
}

fn exists(path: &str) -> bool {
    let wide: Vec<u16> = path.encode_utf16().chain([0]).collect();
    unsafe { GetFileAttributesW(PCWSTR(wide.as_ptr())) != INVALID_FILE_ATTRIBUTES }
}

/// # Safety
/// Called by Windows.
#[no_mangle]
pub unsafe extern "system" fn DllMain(module: HMODULE, reason: u32, reserved: *mut c_void) -> BOOL {
    let ok = catch_unwind(|| match reason {
        DLL_PROCESS_ATTACH => {
            INSTANCE.store(module.0 as isize, SeqCst);
            let _ = DisableThreadLibraryCalls(module);
            // Never in a game
            module_path(0).is_some_and(|p| !ukcore::games::keep_out(&String::from_utf16_lossy(&p), exists))
        }
        DLL_PROCESS_DETACH if reserved.is_null() => {
            ukcore::mapping::close();
            true
        }
        _ => true,
    });
    ok.unwrap_or(false).into()
}
