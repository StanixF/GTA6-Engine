//! CPU events for PIX, without a build-time dependency on its runtime.
//!
//! Microsoft's thread ABI exports are used directly. If PIX is not attached,
//! or `WinPixEventRuntime-1.0.dll` is absent, every event is a no-op. An event
//! begins and ends on the same thread, as required for CPU events.

use std::ffi::CStr;
use std::sync::OnceLock;

use windows::core::PCSTR;
use windows_sys::Win32::Foundation::FreeLibrary;
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

type Begin = unsafe extern "system" fn(u32, PCSTR);
type End = unsafe extern "system" fn();

#[derive(Clone, Copy)]
struct Api {
    begin: Begin,
    end: End,
}

fn api() -> &'static Option<Api> {
    static API: OnceLock<Option<Api>> = OnceLock::new();
    API.get_or_init(|| {
        let name: Vec<u16> = "WinPixEventRuntime-1.0.dll"
            .encode_utf16()
            .chain([0])
            .collect();
        // SAFETY: a NUL-terminated DLL name; a failed load simply disables PIX.
        let module = unsafe { LoadLibraryW(name.as_ptr()) };
        if module.is_null() {
            return None;
        }
        // SAFETY: the loaded module and NUL-terminated export names.
        let (begin, end) = unsafe {
            (
                GetProcAddress(module, c"PIXBeginEventOnThread".as_ptr().cast()),
                GetProcAddress(module, c"PIXEndEventOnThread".as_ptr().cast()),
            )
        };
        if begin.is_none() || end.is_none() {
            // The reference is not needed when the ABI is unavailable.
            // SAFETY: this is our successful LoadLibraryW reference.
            unsafe { FreeLibrary(module) };
            return None;
        }
        // SAFETY: Microsoft documents these exact exports and signatures. The
        // module is deliberately never freed: PIX may retain the function
        // addresses while a capture is active, and a raw handle has no
        // destructor to skip.
        let begin = unsafe {
            std::mem::transmute::<unsafe extern "system" fn() -> isize, Begin>(begin.unwrap())
        };
        let end = unsafe {
            std::mem::transmute::<unsafe extern "system" fn() -> isize, End>(end.unwrap())
        };
        Some(Api { begin, end })
    })
}

/// One CPU event. Dropping it ends the event on the thread that began it.
#[must_use = "dropping the event is what ends the PIX region"]
pub(crate) struct Event(Option<&'static Api>);

impl Drop for Event {
    fn drop(&mut self) {
        if let Some(api) = self.0 {
            // SAFETY: this thread began the event through the same API.
            unsafe { (api.end)() };
        }
    }
}

fn begin(name: &'static CStr, color: u32) -> Event {
    let api = api().as_ref();
    if let Some(api) = api {
        // SAFETY: the name is NUL-terminated and lives for the process; this
        // call is balanced by Event::drop on the same thread.
        unsafe { (api.begin)(color, PCSTR(name.as_ptr().cast())) };
    }
    Event(api)
}

pub(crate) fn preparation() -> Event {
    begin(c"GTA6 preparation", 0xff_4c_78_d2)
}

pub(crate) fn submission() -> Event {
    begin(c"GTA6 submission", 0xff_e6_8a_00)
}

pub(crate) fn readback() -> Event {
    begin(c"GTA6 readback", 0xff_2f_a8_5f)
}

pub(crate) fn present() -> Event {
    begin(c"GTA6 DXGI Present", 0xff_9b_59_b6)
}
