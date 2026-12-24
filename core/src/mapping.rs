//! Opens the shared memory of link.rs.

use crate::link::LinkView;
use std::sync::Mutex;
use windows::core::{Owned, HSTRING, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HLOCAL, INVALID_HANDLE_VALUE};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{
    GetTokenInformation, TokenUser, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER,
};
use windows::Win32::System::Memory::{
    CreateFileMappingW, MapViewOfFile, OpenFileMappingW, UnmapViewOfFile, FILE_MAP_READ, FILE_MAP_WRITE,
    MEMORY_MAPPED_VIEW_ADDRESS, PAGE_READWRITE,
};
use windows::Win32::System::StationsAndDesktops::{GetThreadDesktop, GetUserObjectInformationW, UOI_NAME};
use windows::Win32::System::Threading::{GetCurrentProcess, GetCurrentThreadId, OpenProcessToken};

/// The handle, and the view. The handle is kept too: Windows forgets the name when the last one
/// is closed, and UniKeyGame would not find the same memory when it is started again.
// A program may have several text services, one per thread
static OPEN: Mutex<(usize, usize)> = Mutex::new((0, 0));

/// The keyboard hooks belong to a desktop, and so does the link.
fn link_name() -> Option<HSTRING> {
    let mut desktop = [0u16; 100];
    unsafe {
        let d = GetThreadDesktop(GetCurrentThreadId()).ok()?;
        let size = size_of_val(&desktop) as u32;
        GetUserObjectInformationW(HANDLE(d.0), UOI_NAME, Some(desktop.as_mut_ptr().cast()), size, None).ok()?;
    }
    let len = desktop.iter().position(|&c| c == 0)?;
    Some(HSTRING::from(format!("Local\\UniKeyGame.Tsf.3.{}", String::from_utf16_lossy(&desktop[..len]))))
}

/// If UniKeyGame runs as administrator the other programs could not write. Only this user may
/// use the link, with the normal integrity level. The caller owns the memory.
fn link_security() -> Option<Owned<HLOCAL>> {
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).ok()?;
        let token = Owned::new(token);
        let mut info = [0u64; 32]; // TOKEN_USER and its SID, aligned
        let mut len = 0;
        let size = size_of_val(&info) as u32;
        GetTokenInformation(*token, TokenUser, Some(info.as_mut_ptr().cast()), size, &mut len).ok()?;
        let user = &*info.as_ptr().cast::<TOKEN_USER>();
        let mut sid = PWSTR::null();
        ConvertSidToStringSidW(user.User.Sid, &mut sid).ok()?;
        let _free = Owned::new(HLOCAL(sid.0.cast()));
        let text = HSTRING::from(format!("D:P(A;;GA;;;{})(A;;GA;;;SY)S:(ML;;NW;;;ME)", sid.to_string().ok()?));
        let mut sd = PSECURITY_DESCRIPTOR::default();
        ConvertStringSecurityDescriptorToSecurityDescriptorW(&text, SDDL_REVISION_1, &mut sd, None).ok()?;
        Some(Owned::new(HLOCAL(sd.0)))
    }
}

/// The view of this desktop, None if it does not exist. It stays open until the end of the
/// program. `create`: for UniKeyGame only.
pub fn open(create: bool) -> Option<&'static LinkView> {
    let mut kept = OPEN.lock().unwrap_or_else(|e| e.into_inner());
    if kept.1 == 0 {
        let name = link_name()?;
        let access = FILE_MAP_READ | FILE_MAP_WRITE;
        unsafe {
            let mapping = if create {
                // It may still exist: the programs keep it open when UniKeyGame ends
                let sd = link_security()?;
                let sa = SECURITY_ATTRIBUTES {
                    nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
                    lpSecurityDescriptor: sd.0,
                    bInheritHandle: false.into(),
                };
                let size = size_of::<LinkView>() as u32;
                CreateFileMappingW(INVALID_HANDLE_VALUE, Some(&sa), PAGE_READWRITE, 0, size, &name)
            } else {
                OpenFileMappingW(access.0, false, &name)
            };
            let mapping = Owned::new(mapping.ok()?);
            let view = MapViewOfFile(*mapping, access, 0, 0, size_of::<LinkView>()).Value as usize;
            if view != 0 {
                *kept = (mapping.0 as usize, view);
                std::mem::forget(mapping);
            }
        }
    }
    // Every field is atomic, and any value is valid
    (kept.1 != 0).then(|| unsafe { &*(kept.1 as *const LinkView) })
}

/// # Safety
/// Nothing may use the view any more. For the text service, when its DLL is unloaded.
pub unsafe fn close() {
    let (mapping, view) = std::mem::take(&mut *OPEN.lock().unwrap_or_else(|e| e.into_inner()));
    if view != 0 {
        let _ = UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS { Value: view as *mut _ });
        let _ = CloseHandle(HANDLE(mapping as *mut _));
    }
}
