//! Make a Win32 trackbar speak a text value ("-8 dB") instead of its numeric position.
//! Same technique as OSARA's TextSliderUiaProvider (osara/src/uia.cpp, GPL v2):
//! - a UIA provider for the slider HWND implementing the Value pattern, answered from
//!   WM_GETOBJECT through a window subclass;
//! - the MSAA value overridden with IAccPropServices for older clients;
//! - value-change events for both APIs.

use std::cell::RefCell;
use windows_core::{AsImpl, IUnknownImpl};
use windows::core::{implement, Interface, Result, BSTR, PCWSTR, VARIANT};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    CHILDID_SELF, EVENT_OBJECT_VALUECHANGE, OBJID_CLIENT, WM_GETOBJECT, WM_NCDESTROY,
};

#[implement(IRawElementProviderSimple, IValueProvider)]
pub struct TextSlider {
    hwnd: HWND,
    value: RefCell<String>,
}

impl IRawElementProviderSimple_Impl for TextSlider_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(ProviderOptions_ServerSideProvider | ProviderOptions_UseComThreading)
    }

    fn GetPatternProvider(&self, patternid: UIA_PATTERN_ID) -> Result<windows::core::IUnknown> {
        if patternid == UIA_ValuePatternId {
            let v: IValueProvider = self.to_interface();
            return v.cast();
        }
        // "No such pattern" is S_OK with a null pointer.
        Err(windows::core::Error::empty())
    }

    fn GetPropertyValue(&self, propertyid: UIA_PROPERTY_ID) -> Result<VARIANT> {
        if propertyid == UIA_ControlTypePropertyId {
            return Ok(VARIANT::from(UIA_SliderControlTypeId.0));
        }
        // Everything else (name from the label, rectangle, focus) comes from the host provider.
        Ok(VARIANT::default())
    }

    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        unsafe { UiaHostProviderFromHwnd(self.hwnd) }
    }
}

impl IValueProvider_Impl for TextSlider_Impl {
    fn SetValue(&self, _val: &PCWSTR) -> Result<()> {
        Err(windows::Win32::Foundation::E_NOTIMPL.into())
    }
    fn Value(&self) -> Result<BSTR> {
        Ok(BSTR::from(self.value.borrow().as_str()))
    }
    fn IsReadOnly(&self) -> Result<windows::Win32::Foundation::BOOL> {
        Ok(false.into())
    }
}

/// Owns the provider and the subclass for one slider window.
pub struct Handle {
    hwnd: HWND,
    provider: IRawElementProviderSimple,
    acc_props: Option<IAccPropServices>,
}

const SUBCLASS_ID: usize = 0x5541_4441; // "UADA"

unsafe extern "system" fn subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    data: usize,
) -> LRESULT {
    match msg {
        WM_GETOBJECT if lparam.0 as i32 == UiaRootObjectId => {
            let provider = &*(data as *const IRawElementProviderSimple);
            return UiaReturnRawElementProvider(hwnd, wparam, lparam, provider);
        }
        WM_NCDESTROY => {
            let _ = RemoveWindowSubclass(hwnd, Some(subclass_proc), SUBCLASS_ID);
        }
        _ => {}
    }
    DefSubclassProc(hwnd, msg, wparam, lparam)
}

impl Handle {
    /// Attach to a slider. The returned Handle must outlive the window (drop it after
    /// destroying the window).
    pub fn attach(hwnd: HWND) -> Box<Handle> {
        let provider: IRawElementProviderSimple =
            TextSlider { hwnd, value: RefCell::new(String::new()) }.into();
        let acc_props: Option<IAccPropServices> =
            unsafe { CoCreateInstance(&CAccPropServices, None, CLSCTX_INPROC_SERVER).ok() };
        let handle = Box::new(Handle { hwnd, provider, acc_props });
        unsafe {
            let _ = SetWindowSubclass(
                hwnd,
                Some(subclass_proc),
                SUBCLASS_ID,
                &handle.provider as *const IRawElementProviderSimple as usize,
            );
        }
        handle
    }

    /// Set the text value. With `announce`, fire value-change events so the screen reader
    /// speaks it if the slider has focus.
    pub fn set_value(&self, text: &str, announce: bool) {
        unsafe {
            let slider: &TextSlider = self.provider.as_impl();
            let old = slider.value.replace(text.to_string());
            if let Some(acc) = &self.acc_props {
                let w: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
                let _ = acc.SetHwndPropStr(
                    self.hwnd,
                    OBJID_CLIENT.0 as u32,
                    CHILDID_SELF,
                    PROPID_ACC_VALUE,
                    PCWSTR(w.as_ptr()),
                );
            }
            if announce {
                let _ = UiaRaiseAutomationPropertyChangedEvent(
                    &self.provider,
                    UIA_ValueValuePropertyId,
                    &VARIANT::from(BSTR::from(old.as_str())),
                    &VARIANT::from(BSTR::from(text)),
                );
                windows::Win32::UI::Accessibility::NotifyWinEvent(
                    EVENT_OBJECT_VALUECHANGE,
                    self.hwnd,
                    OBJID_CLIENT.0,
                    CHILDID_SELF as i32,
                );
            }
        }
    }
}
