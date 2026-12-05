use windows_sys::Win32::Foundation::{HWND, LPARAM};
use windows_sys::Win32::Graphics::Dwm::{
    DWMWA_BORDER_COLOR, DWMWA_WINDOW_CORNER_PREFERENCE, DwmSetWindowAttribute,
};
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::BOOL;

unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    unsafe {
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid != GetCurrentProcessId() {
            return 1;
        }
        let mut buf = [0u16; 64];
        let len = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
        if len <= 0 {
            return 1;
        }
        if String::from_utf16_lossy(&buf[..len as usize]) == "Sweep" {
            *(lparam as *mut isize) = hwnd as isize;
            return 0;
        }
        1
    }
}

pub(crate) fn find_sweep_window() -> Option<isize> {
    let mut found: isize = 0;
    unsafe {
        EnumWindows(Some(enum_proc), &mut found as *mut isize as LPARAM);
    }
    (found != 0).then_some(found)
}

pub(crate) fn strip_caption(hwnd: isize) -> bool {
    unsafe {
        let hwnd = hwnd as HWND;
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
        let mask = (WS_CAPTION | WS_THICKFRAME) as isize;
        if style & mask == 0 {
            return true;
        }
        SetWindowLongPtrW(hwnd, GWL_STYLE, style & !mask);
        SetWindowPos(
            hwnd,
            std::ptr::null_mut(),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED,
        ) != 0
    }
}

pub(crate) fn set_border_color(hwnd: isize, colorref: u32) {
    unsafe {
        DwmSetWindowAttribute(
            hwnd as HWND,
            DWMWA_BORDER_COLOR as u32,
            &colorref as *const u32 as *const std::ffi::c_void,
            std::mem::size_of::<u32>() as u32,
        );
    }
}

pub(crate) fn set_corner_round(hwnd: isize) {
    unsafe {
        let round: u32 = 2;
        DwmSetWindowAttribute(
            hwnd as HWND,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            &round as *const u32 as *const std::ffi::c_void,
            std::mem::size_of::<u32>() as u32,
        );
    }
}

pub(crate) fn minimize(hwnd: isize) {
    unsafe {
        SendMessageW(hwnd as HWND, WM_SYSCOMMAND, SC_MINIMIZE as usize, 0);
    }
}

pub(crate) fn is_zoomed(hwnd: isize) -> bool {
    unsafe { IsZoomed(hwnd as HWND) != 0 }
}

pub(crate) fn toggle_zoom(hwnd: isize) {
    unsafe {
        let hwnd = hwnd as HWND;
        let cmd = if IsZoomed(hwnd) != 0 {
            SC_RESTORE
        } else {
            SC_MAXIMIZE
        };
        SendMessageW(hwnd, WM_SYSCOMMAND, cmd as usize, 0);
    }
}
