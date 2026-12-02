use super::*;
pub fn open_browser(url: &str) -> Result<()> {
    use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    let op = "open\0".encode_utf16().collect::<Vec<_>>();
    let url = url.encode_utf16().chain(Some(0)).collect::<Vec<_>>();
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            op.as_ptr(),
            url.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    if result as isize <= 32 {
        return Err("Windows could not open the browser".into());
    }
    Ok(())
}
pub fn clipboard(text: &str) -> Result<()> {
    use windows_sys::Win32::{
        Foundation::GlobalFree,
        System::{DataExchange::*, Memory::*},
    };
    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return Err("Clipboard is busy; retry Copy".into());
        }
        let result = (|| {
            let bytes = text.encode_utf16().chain(Some(0)).collect::<Vec<_>>();
            let mem = GlobalAlloc(GMEM_MOVEABLE, bytes.len() * 2);
            if mem.is_null() {
                return Err("Clipboard allocation failed".into());
            }
            let ptr = GlobalLock(mem);
            if ptr.is_null() {
                GlobalFree(mem);
                return Err("Clipboard allocation failed".into());
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr.cast(), bytes.len());
            GlobalUnlock(mem);
            if EmptyClipboard() == 0 || SetClipboardData(13, mem).is_null() {
                GlobalFree(mem);
                return Err("Cannot write clipboard".into());
            }
            Ok(())
        })();
        CloseClipboard();
        result
    }
}
