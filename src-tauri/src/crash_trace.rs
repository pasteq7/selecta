//! Debug builds only: print a native stack trace when the process hits an illegal instruction
//! (`0xC000001D`). That crash bypasses Windows error reporting under `tauri dev`, so without this
//! hook it leaves no record. The handler only reports; Windows then handles the crash as usual.

use std::{
    ffi::c_void,
    sync::atomic::{AtomicBool, Ordering},
};

const ILLEGAL_INSTRUCTION: u32 = 0xC000_001D;
const CONTINUE_SEARCH: i32 = 0;

#[repr(C)]
struct ExceptionRecord {
    code: u32,
    flags: u32,
    record: *mut ExceptionRecord,
    address: *mut c_void,
}
#[repr(C)]
struct ExceptionPointers {
    record: *mut ExceptionRecord,
    context: *mut c_void,
}

#[link(name = "kernel32")]
extern "system" {
    fn AddVectoredExceptionHandler(
        first: u32,
        handler: unsafe extern "system" fn(*mut ExceptionPointers) -> i32,
    ) -> *mut c_void;
    fn GetModuleHandleW(name: *const u16) -> *mut c_void;
}

static REPORTED: AtomicBool = AtomicBool::new(false);

unsafe extern "system" fn handler(info: *mut ExceptionPointers) -> i32 {
    let record = unsafe { info.as_ref().and_then(|i| i.record.as_ref()) };
    let Some(record) = record else {
        return CONTINUE_SEARCH;
    };
    if record.code != ILLEGAL_INSTRUCTION || REPORTED.swap(true, Ordering::SeqCst) {
        return CONTINUE_SEARCH;
    }
    let base = unsafe { GetModuleHandleW(std::ptr::null()) } as usize;
    let address = record.address as usize;
    let thread = std::thread::current();
    eprintln!(
        "\n[crash-trace] illegal instruction at {address:#x} (exe+{:#x}) on thread {:?}\n{}",
        address.wrapping_sub(base),
        thread.name().unwrap_or("<unnamed>"),
        std::backtrace::Backtrace::force_capture()
    );
    CONTINUE_SEARCH
}

pub fn install() {
    unsafe {
        AddVectoredExceptionHandler(1, handler);
    }
}
