use cc_core::{CcError, CcResult};

use crate::dto::InjectionResult;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetIdentity {
    pub hwnd: isize,
    pub pid: u32,
    pub process_start_time: u64,
    pub process_path: String,
    pub class_name: String,
    pub title: String,
}

impl TargetIdentity {
    pub fn display_name(&self) -> String {
        let executable = self
            .process_path
            .rsplit(['\\', '/'])
            .next()
            .unwrap_or(&self.process_path);
        let title = self.title.trim();
        if title.is_empty() {
            executable.to_string()
        } else {
            format!("{executable} - {title}")
        }
    }
}

pub fn copy_to_clipboard(text: &str) -> CcResult<()> {
    let mut clipboard = arboard::Clipboard::new()
        .map_err(|error| CcError::new("CLIPBOARD_UNAVAILABLE", format!("无法访问剪贴板: {error}")))?;
    clipboard
        .set_text(text)
        .map_err(|error| CcError::new("CLIPBOARD_WRITE_FAILED", format!("无法写入剪贴板: {error}")))
}

#[cfg(target_os = "windows")]
mod windows_impl {
    use std::ffi::c_void;
    use std::thread;
    use std::time::Duration;

    use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, HWND, LPARAM, WPARAM};
    use windows_sys::Win32::System::Threading::{
        GetProcessTimes, OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP,
        VIRTUAL_KEY, VK_CONTROL, VK_V,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetClassNameW, GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId, IsWindow,
        SetForegroundWindow,
    };

    use super::TargetIdentity;

    unsafe fn wide_string(buffer: &[u16]) -> String {
        let length = buffer
            .iter()
            .position(|unit| *unit == 0)
            .unwrap_or(buffer.len());
        String::from_utf16_lossy(&buffer[..length])
    }

    fn process_start_time(process: *mut c_void) -> Option<u64> {
        let mut creation = FILETIME {
            dwLowDateTime: 0,
            dwHighDateTime: 0,
        };
        let mut exit = FILETIME {
            dwLowDateTime: 0,
            dwHighDateTime: 0,
        };
        let mut kernel = FILETIME {
            dwLowDateTime: 0,
            dwHighDateTime: 0,
        };
        let mut user = FILETIME {
            dwLowDateTime: 0,
            dwHighDateTime: 0,
        };
        let ok = unsafe {
            GetProcessTimes(
                process,
                &mut creation,
                &mut exit,
                &mut kernel,
                &mut user,
            )
        };
        if ok == 0 {
            return None;
        }
        Some(((creation.dwHighDateTime as u64) << 32) | creation.dwLowDateTime as u64)
    }

    fn process_path(process: *mut c_void) -> Option<String> {
        let mut buffer = vec![0u16; 32_768];
        let mut size = buffer.len() as u32;
        let ok = unsafe { QueryFullProcessImageNameW(process, 0, buffer.as_mut_ptr(), &mut size) };
        (ok != 0).then(|| String::from_utf16_lossy(&buffer[..size as usize]))
    }

    pub fn capture() -> Option<TargetIdentity> {
        unsafe {
            let hwnd = GetForegroundWindow();
            if hwnd.is_null() {
                return None;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, &mut pid);
            if pid == 0 {
                return None;
            }
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if process.is_null() {
                return None;
            }
            let start = process_start_time(process);
            let path = process_path(process);
            CloseHandle(process);
            let start = start?;
            let path = path?;

            let mut class_buffer = [0u16; 256];
            let class_length =
                GetClassNameW(hwnd, class_buffer.as_mut_ptr(), class_buffer.len() as i32);
            let mut title_buffer = [0u16; 1024];
            let title_length =
                GetWindowTextW(hwnd, title_buffer.as_mut_ptr(), title_buffer.len() as i32);
            let class_name = if class_length > 0 {
                wide_string(&class_buffer[..class_length as usize])
            } else {
                String::new()
            };
            let title = if title_length > 0 {
                wide_string(&title_buffer[..title_length as usize])
            } else {
                String::new()
            };
            Some(TargetIdentity {
                hwnd: hwnd as isize,
                pid,
                process_start_time: start,
                process_path: path,
                class_name,
                title,
            })
        }
    }

    pub fn validate(identity: &TargetIdentity) -> bool {
        unsafe {
            let hwnd = identity.hwnd as HWND;
            if IsWindow(hwnd) == 0 {
                return false;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, &mut pid);
            if pid != identity.pid {
                return false;
            }
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if process.is_null() {
                return false;
            }
            let start = process_start_time(process);
            let path = process_path(process);
            CloseHandle(process);
            if start != Some(identity.process_start_time) || path.as_deref() != Some(&identity.process_path) {
                return false;
            }
            let mut class_buffer = [0u16; 256];
            let class_length =
                GetClassNameW(hwnd, class_buffer.as_mut_ptr(), class_buffer.len() as i32);
            let class_name = if class_length > 0 {
                wide_string(&class_buffer[..class_length as usize])
            } else {
                String::new()
            };
            let mut title_buffer = [0u16; 1024];
            let title_length =
                GetWindowTextW(hwnd, title_buffer.as_mut_ptr(), title_buffer.len() as i32);
            let title = if title_length > 0 {
                wide_string(&title_buffer[..title_length as usize])
            } else {
                String::new()
            };
            class_name == identity.class_name && title == identity.title
        }
    }

    pub fn focus_and_paste(identity: &TargetIdentity) -> bool {
        unsafe {
            let hwnd = identity.hwnd as HWND;
            if !validate(identity) {
                return false;
            }
            SetForegroundWindow(hwnd);
            thread::sleep(Duration::from_millis(80));
            if GetForegroundWindow() != hwnd || !validate(identity) {
                return false;
            }
            send_key(VK_CONTROL, false)
                && send_key(VK_V, false)
                && send_key(VK_V, true)
                && send_key(VK_CONTROL, true)
        }
    }

    unsafe fn send_key(virtual_key: VIRTUAL_KEY, key_up: bool) -> bool {
        let input = INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: virtual_key,
                    wScan: 0,
                    dwFlags: if key_up { KEYEVENTF_KEYUP } else { 0 },
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        };
        unsafe {
            SendInput(
                1,
                &input,
                std::mem::size_of::<INPUT>() as i32,
            ) == 1
        }
    }

    #[allow(dead_code)]
    fn _keep_types(_: WPARAM, _: LPARAM, _: *mut c_void) {}
}

#[cfg(target_os = "windows")]
pub fn capture_foreground_window() -> Option<TargetIdentity> {
    windows_impl::capture()
}

#[cfg(not(target_os = "windows"))]
pub fn capture_foreground_window() -> Option<TargetIdentity> {
    None
}

#[cfg(target_os = "windows")]
pub fn inject_into_target(text: &str, target: Option<&TargetIdentity>) -> InjectionResult {
    if let Err(error) = copy_to_clipboard(text) {
        return InjectionResult {
            outcome: "fallback".into(),
            message: error.message,
        };
    }
    let Some(target) = target else {
        return InjectionResult {
            outcome: "fallback".into(),
            message: "no_target".into(),
        };
    };
    if windows_impl::focus_and_paste(target) {
        InjectionResult {
            outcome: "injected".into(),
            message: target.display_name(),
        }
    } else {
        InjectionResult {
            outcome: "fallback".into(),
            message: "target_changed".into(),
        }
    }
}

#[cfg(not(target_os = "windows"))]
pub fn inject_into_target(text: &str, _target: Option<&TargetIdentity>) -> InjectionResult {
    if let Err(error) = copy_to_clipboard(text) {
        return InjectionResult {
            outcome: "fallback".into(),
            message: error.message,
        };
    }
    InjectionResult {
        outcome: "fallback".into(),
        message: "platform_not_supported".into(),
    }
}

