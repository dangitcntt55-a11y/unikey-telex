//! The word must look like normal text, not underlined like Japanese.

use crate::Alive;
use std::cell::Cell;
use windows::core::{implement, Result, BSTR, GUID};
use windows::Win32::Foundation::{E_NOTIMPL, S_FALSE};
use windows::Win32::UI::TextServices::*;

pub const PLAIN: GUID = GUID::from_u128(0xb0a3d6f2_58c1_4c7a_a4e9_0d2f6b8e7c13);

#[implement(ITfDisplayAttributeInfo)]
pub struct Plain(Alive);

impl Plain {
    pub fn new() -> Plain {
        Plain(Alive::new())
    }
}

impl ITfDisplayAttributeInfo_Impl for Plain_Impl {
    fn GetGUID(&self) -> Result<GUID> {
        Ok(PLAIN)
    }
    fn GetDescription(&self) -> Result<BSTR> {
        Ok(BSTR::from("UniKey"))
    }
    fn GetAttributeInfo(&self, out: *mut TF_DISPLAYATTRIBUTE) -> Result<()> {
        // default colours
        let plain = TF_DISPLAYATTRIBUTE { lsStyle: TF_LS_NONE, bAttr: TF_ATTR_INPUT, ..Default::default() };
        unsafe { out.write(plain) };
        Ok(())
    }
    fn SetAttributeInfo(&self, _: *const TF_DISPLAYATTRIBUTE) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn Reset(&self) -> Result<()> {
        Ok(())
    }
}

/// The list of our attributes: only this one.
#[implement(IEnumTfDisplayAttributeInfo)]
pub struct List {
    done: Cell<bool>,
    _alive: Alive,
}

impl List {
    pub fn new(done: bool) -> List {
        List { done: Cell::new(done), _alive: Alive::new() }
    }
}

impl IEnumTfDisplayAttributeInfo_Impl for List_Impl {
    fn Clone(&self) -> Result<IEnumTfDisplayAttributeInfo> {
        Ok(List::new(self.done.get()).into())
    }
    fn Next(&self, count: u32, out: *mut Option<ITfDisplayAttributeInfo>, fetched: *mut u32) -> Result<()> {
        let n = (count > 0 && !self.done.replace(true)) as u32;
        unsafe {
            if n > 0 {
                out.write(Some(Plain::new().into()));
            }
            if !fetched.is_null() {
                *fetched = n;
            }
        }
        if n == count { Ok(()) } else { Err(S_FALSE.into()) }
    }
    fn Reset(&self) -> Result<()> {
        self.done.set(false);
        Ok(())
    }
    fn Skip(&self, count: u32) -> Result<()> {
        if count > 0 {
            self.done.set(true);
        }
        Ok(())
    }
}
