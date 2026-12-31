//! What NOIR draws, in words: for screen readers such as Narrator, and for the tests. Windows only sees a picture, so
//! every window answers for the buttons and texts in it through UI Automation.
//!
//! Windows calls these objects from threads of its own. They hold no state and ask the window each time.
#![allow(non_upper_case_globals)] // The names are Windows' own.
use crate::gfx::{M_PRESS, Thing, things};
use windows::Win32::{
    Foundation::*,
    System::{Com::SAFEARRAY, Ole::*, Variant::*},
    UI::{Accessibility::*, WindowsAndMessaging::*},
};
use windows::core::*;

/// Answers WM_GETOBJECT, if it is UI Automation that asks.
pub fn answer(h: HWND, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
    (l.0 as i32 == UiaRootObjectId).then(|| {
        let root: IRawElementProviderSimple = Root(h).into();
        unsafe { UiaReturnRawElementProvider(h, w, l, &root) }
    })
}

/// Tells a screen reader that Tab moved on.
pub fn focused(h: HWND, id: usize) {
    unsafe {
        if id != 0 && UiaClientsAreListening().as_bool() {
            let item: IRawElementProviderSimple = Item(h, id).into();
            _ = UiaRaiseAutomationEvent(&item, UIA_AutomationFocusChangedEventId);
        }
    }
}

#[implement(IRawElementProviderSimple, IRawElementProviderFragment, IRawElementProviderFragmentRoot)]
struct Root(HWND);

/// One button or text, by its `Thing::key`.
#[implement(IRawElementProviderSimple, IRawElementProviderFragment, IInvokeProvider)]
struct Item(HWND, usize);

/// Null, which is not an error here.
fn nothing<T>() -> Result<T> {
    Err(Error::empty())
}

fn child(h: HWND, t: Option<&Thing>) -> Result<IRawElementProviderFragment> {
    t.map_or(nothing(), |t| Ok(Item(h, t.key).into()))
}

impl IRawElementProviderSimple_Impl for Root_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(ProviderOptions_ServerSideProvider)
    }
    fn GetPatternProvider(&self, _: UIA_PATTERN_ID) -> Result<IUnknown> {
        nothing()
    }
    fn GetPropertyValue(&self, _: UIA_PROPERTY_ID) -> Result<VARIANT> {
        Ok(VARIANT::default()) // Windows knows the window's own.
    }
    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        unsafe { UiaHostProviderFromHwnd(self.0) }
    }
}

impl IRawElementProviderFragment_Impl for Root_Impl {
    fn Navigate(&self, to: NavigateDirection) -> Result<IRawElementProviderFragment> {
        let all = things(self.0);
        child(
            self.0,
            match to {
                NavigateDirection_FirstChild => all.first(),
                NavigateDirection_LastChild => all.last(),
                _ => None,
            },
        )
    }
    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        nothing()
    }
    fn BoundingRectangle(&self) -> Result<UiaRect> {
        let mut r = RECT::default();
        unsafe { GetWindowRect(self.0, &mut r)? };
        Ok(uia_rect(r))
    }
    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        nothing()
    }
    fn SetFocus(&self) -> Result<()> {
        Ok(())
    }
    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        Ok(self.to_interface())
    }
}

impl IRawElementProviderFragmentRoot_Impl for Root_Impl {
    fn ElementProviderFromPoint(&self, x: f64, y: f64) -> Result<IRawElementProviderFragment> {
        let p = POINT { x: x as i32, y: y as i32 };
        let all = things(self.0);
        match all.iter().rev().find(|t| unsafe { windows::Win32::Graphics::Gdi::PtInRect(&t.rect, p).as_bool() }) {
            Some(t) => Ok(Item(self.0, t.key).into()),
            None => Ok(self.to_interface()),
        }
    }
    fn GetFocus(&self) -> Result<IRawElementProviderFragment> {
        child(self.0, things(self.0).iter().find(|t| t.focused))
    }
}

impl Item_Impl {
    fn thing(&self) -> Result<Thing> {
        // It can be gone by now, as after a menu closed.
        things(self.0).into_iter().find(|t| t.key == self.1).ok_or(HRESULT(UIA_E_ELEMENTNOTAVAILABLE as i32).into())
    }
}

impl IRawElementProviderSimple_Impl for Item_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(ProviderOptions_ServerSideProvider)
    }
    fn GetPatternProvider(&self, id: UIA_PATTERN_ID) -> Result<IUnknown> {
        if id == UIA_InvokePatternId && self.thing()?.button { self.to_interface::<IInvokeProvider>().cast() } else { nothing() }
    }
    fn GetPropertyValue(&self, id: UIA_PROPERTY_ID) -> Result<VARIANT> {
        let t = self.thing()?;
        Ok(match id {
            UIA_NamePropertyId => t.name.as_str().into(),
            UIA_HelpTextPropertyId => t.help.as_str().into(),
            UIA_AutomationIdPropertyId => t.key.to_string().as_str().into(),
            UIA_ControlTypePropertyId => (if t.button { UIA_ButtonControlTypeId } else { UIA_TextControlTypeId }).0.into(),
            UIA_HasKeyboardFocusPropertyId => t.focused.into(),
            UIA_IsKeyboardFocusablePropertyId => t.button.into(),
            UIA_IsEnabledPropertyId | UIA_IsControlElementPropertyId | UIA_IsContentElementPropertyId => true.into(),
            _ => VARIANT::default(),
        })
    }
    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        nothing()
    }
}

impl IRawElementProviderFragment_Impl for Item_Impl {
    fn Navigate(&self, to: NavigateDirection) -> Result<IRawElementProviderFragment> {
        if to == NavigateDirection_Parent {
            return Ok(Root(self.0).into());
        }
        let all = things(self.0);
        let at = all.iter().position(|t| t.key == self.1);
        child(
            self.0,
            match to {
                NavigateDirection_NextSibling => at.and_then(|i| all.get(i + 1)),
                NavigateDirection_PreviousSibling => at.and_then(|i| i.checked_sub(1)).and_then(|i| all.get(i)),
                _ => None,
            },
        )
    }
    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        unsafe {
            let a = SafeArrayCreateVector(VT_I4, 0, 2);
            for (i, v) in [UiaAppendRuntimeId as i32, self.1 as i32].iter().enumerate() {
                SafeArrayPutElement(a, &(i as i32), v as *const i32 as _)?;
            }
            Ok(a)
        }
    }
    fn BoundingRectangle(&self) -> Result<UiaRect> {
        Ok(uia_rect(self.thing()?.rect))
    }
    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        nothing()
    }
    fn SetFocus(&self) -> Result<()> {
        Ok(())
    }
    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        Ok(Root(self.0).into())
    }
}

impl IInvokeProvider_Impl for Item_Impl {
    fn Invoke(&self) -> Result<()> {
        // Posted: the caller must not wait for what the button does.
        unsafe { PostMessageW(Some(self.0), M_PRESS, WPARAM(self.1), LPARAM(0)) }
    }
}

fn uia_rect(r: RECT) -> UiaRect {
    UiaRect { left: r.left as _, top: r.top as _, width: (r.right - r.left) as _, height: (r.bottom - r.top) as _ }
}
