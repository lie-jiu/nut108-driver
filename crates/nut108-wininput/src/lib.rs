//! Windows 后台物理按键：Raw Input（`RIDEV_INPUTSINK`）。
//!
//! 只读按键，所以不需要低级 hook，也不需要驱动或管理员：消息窗口即使不在
//! 前台，`RegisterRawInputDevices` 仍会把 `WM_INPUT` 投递到它。设备过滤靠
//! `WM_INPUT` 的 `hDevice` → `GetRawInputDeviceInfoW(RIDI_DEVICENAME)`，路径里
//! 带 `VID_342D&PID_E554`。
//!
//! 参考实现：keymapper.rs 的 `src/platform/windows/raw_input.rs`（BSD-3）。
//!
//! 本 crate 是这套机制的唯一边界：上层只交出「HID usage → 逻辑灯」表和两个
//! 回调，拿不到任何 Win32 类型，也就不需要 unsafe。
//!
//! **只在 Windows 上有内容**：其它平台整个 crate 编成空 lib，
//! Linux 侧的按键旁路仍然走 `service/snake.rs` 的 `/dev/input`。

#![cfg(windows)]

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use windows_sys::Win32::Foundation::{HANDLE, HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::{
    GetRawInputData, GetRawInputDeviceInfoW, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER, RID_INPUT,
    RIDEV_INPUTSINK, RIDI_DEVICENAME, RIM_TYPEKEYBOARD, RegisterRawInputDevices,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, HWND_MESSAGE, MSG, PM_REMOVE,
    PeekMessageW, RegisterClassExW, TranslateMessage, UnregisterClassW, WM_INPUT, WM_KEYDOWN,
    WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP, WNDCLASSEXW,
};

/// 窗口类名；进程内唯一即可。
const CLASS_NAME: &str = "Nut108SnakeKeys";

/// `HID usage → 逻辑灯`表；宽键与孤立键为 `None`。
pub type LedMap = [Option<u8>; 256];

/// 命中一颗键：参数是逻辑灯号，返回是否被接受（放苹果成功）。
pub type OnKey = Arc<dyn Fn(u8) -> bool + Send + Sync>;

/// 诊断日志落点。守护进程是 GUI 子系统程序，没有控制台，只能把行交给调用方。
pub type Log = Arc<dyn Fn(&str) + Send + Sync>;

/// 窗口过程和按键处理共享的上下文（同线程，用 thread_local 传递）。
struct Context {
    map: LedMap,
    on_key: OnKey,
    log: Log,
    /// `hDevice` → 是否属于 NUT108；设备路径查询较贵，按句柄缓存。
    devices: HashMap<usize, bool>,
    /// Ctrl/Alt/Gui 组合位；这些组合留给系统快捷键。
    chords: u8,
}

thread_local! {
    static CONTEXT: RefCell<Option<Context>> = const { RefCell::new(None) };
}

/// 起后台线程；不依赖窗口焦点。
pub fn spawn(map: LedMap, on_key: OnKey, log: Log, stop: Arc<AtomicBool>) -> Vec<JoinHandle<()>> {
    let thread_log = log.clone();
    match thread::Builder::new()
        .name("nut108-snake-keys".into())
        .spawn(move || run(map, on_key, thread_log, stop))
    {
        Ok(handle) => {
            log("贪吃蛇物理按键监听已启动（Windows Raw Input，后台，不需要窗口前台）");
            vec![handle]
        }
        Err(error) => {
            log(&format!("贪吃蛇物理按键监听线程启动失败：{error}"));
            Vec::new()
        }
    }
}

fn run(map: LedMap, on_key: OnKey, log: Log, stop: Arc<AtomicBool>) {
    let class_name: Vec<u16> = CLASS_NAME.encode_utf16().chain([0]).collect();
    let hinstance = unsafe { GetModuleHandleW(null()) };

    let mut wc: WNDCLASSEXW = unsafe { zeroed() };
    wc.cbSize = size_of::<WNDCLASSEXW>() as u32;
    wc.lpfnWndProc = Some(wndproc);
    wc.hInstance = hinstance;
    wc.lpszClassName = class_name.as_ptr();
    if unsafe { RegisterClassExW(&wc) } == 0 {
        log("贪吃蛇物理按键监听：注册窗口类失败");
        return;
    }

    let hwnd = unsafe {
        CreateWindowExW(
            0,
            class_name.as_ptr(),
            class_name.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            null_mut(),
            hinstance,
            null(),
        )
    };
    if hwnd.is_null() {
        log("贪吃蛇物理按键监听：创建消息窗口失败");
        unsafe { UnregisterClassW(class_name.as_ptr(), hinstance) };
        return;
    }

    let device = RAWINPUTDEVICE {
        usUsagePage: 0x01,
        usUsage: 0x06,
        dwFlags: RIDEV_INPUTSINK,
        hwndTarget: hwnd,
    };
    if unsafe { RegisterRawInputDevices(&device, 1, size_of::<RAWINPUTDEVICE>() as u32) } == 0 {
        log("贪吃蛇物理按键监听：注册 Raw Input 失败");
        unsafe {
            DestroyWindow(hwnd);
            UnregisterClassW(class_name.as_ptr(), hinstance);
        }
        return;
    }

    CONTEXT.with(|cell| {
        *cell.borrow_mut() = Some(Context {
            map,
            on_key,
            log,
            devices: HashMap::new(),
            chords: 0,
        });
    });

    while !stop.load(Ordering::Acquire) {
        let mut msg: MSG = unsafe { zeroed() };
        while unsafe { PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) } != 0 {
            unsafe {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        thread::sleep(Duration::from_millis(10));
    }

    CONTEXT.with(|cell| *cell.borrow_mut() = None);
    unsafe {
        DestroyWindow(hwnd);
        UnregisterClassW(class_name.as_ptr(), hinstance);
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_INPUT {
        unsafe { handle_wm_input(lparam) };
        return 0;
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

unsafe fn handle_wm_input(lparam: LPARAM) {
    let raw_handle = lparam as *mut c_void;
    let mut size = 0u32;
    unsafe {
        GetRawInputData(
            raw_handle,
            RID_INPUT,
            null_mut(),
            &mut size,
            size_of::<RAWINPUTHEADER>() as u32,
        );
    }
    if size == 0 {
        return;
    }
    let mut buffer = vec![0u8; size as usize];
    // `pcbSize` 是入参 + 出参：第二次调用必须先把缓冲区字节数填进去。
    // 传 0 会被内核拒掉（`ERROR_INVALID_HANDLE` 6），一个按键都读不出来。
    let mut read = size;
    let got = unsafe {
        GetRawInputData(
            raw_handle,
            RID_INPUT,
            buffer.as_mut_ptr() as *mut c_void,
            &mut read,
            size_of::<RAWINPUTHEADER>() as u32,
        )
    };
    if got == u32::MAX || read == 0 {
        return;
    }
    let raw = unsafe { &*(buffer.as_ptr() as *const RAWINPUT) };
    if raw.header.dwType != RIM_TYPEKEYBOARD {
        return;
    }
    let keyboard = unsafe { raw.data.keyboard };
    let down = keyboard.Message == WM_KEYDOWN || keyboard.Message == WM_SYSKEYDOWN;
    let up = keyboard.Message == WM_KEYUP || keyboard.Message == WM_SYSKEYUP;
    if !down && !up {
        return;
    }

    let vk = keyboard.VKey;
    let handle = raw.header.hDevice as usize;
    CONTEXT.with(|cell| {
        let mut guard = cell.borrow_mut();
        let Some(context) = guard.as_mut() else {
            return;
        };
        let ours = match context.devices.get(&handle) {
            Some(&cached) => cached,
            None => {
                let matched = unsafe { device_path_matches(raw.header.hDevice) };
                context.devices.insert(handle, matched);
                matched
            }
        };
        if !ours {
            return;
        }

        if let Some(bit) = chord_bit(vk) {
            if down {
                context.chords |= bit;
            } else if up {
                context.chords &= !bit;
            }
            return;
        }
        // Shift 不参与放苹果（宽键），也不作为组合键。
        if matches!(vk, 0x10 | 0xA0 | 0xA1) {
            return;
        }
        if !down || context.chords != 0 {
            return;
        }
        let Some(usage) = vk_to_hid(vk) else {
            return;
        };
        let Some(led) = context.map.get(usage as usize).copied().flatten() else {
            return;
        };
        if (context.on_key)(led) {
            (context.log)(&format!("贪吃蛇物理键放苹果：led {led}"));
        }
    });
}

unsafe fn device_path_matches(handle: HANDLE) -> bool {
    if handle.is_null() {
        return false;
    }
    let mut size = 0u32;
    unsafe {
        GetRawInputDeviceInfoW(handle, RIDI_DEVICENAME, null_mut(), &mut size);
    }
    if size == 0 {
        return false;
    }
    let mut name = vec![0u16; size as usize];
    let got = unsafe {
        GetRawInputDeviceInfoW(
            handle,
            RIDI_DEVICENAME,
            name.as_mut_ptr() as *mut c_void,
            &mut size,
        )
    };
    if got == u32::MAX || size == 0 {
        return false;
    }
    let end = name
        .iter()
        .position(|&value| value == 0)
        .unwrap_or(size as usize);
    let path = String::from_utf16_lossy(&name[..end]).to_ascii_uppercase();
    path.contains("VID_342D") && path.contains("PID_E554")
}

/// Ctrl/Alt/Gui 组合位；Shift 返回 `None`。
fn chord_bit(vk: u16) -> Option<u8> {
    Some(match vk {
        0x11 | 0xA2 | 0xA3 => 1, // Control
        0x12 | 0xA4 | 0xA5 => 2, // Alt
        0x5B | 0x5C => 4,        // Win
        _ => return None,
    })
}

/// Windows 虚拟键码（US ANSI）→ HID usage / QMK 基础键码。
fn vk_to_hid(vk: u16) -> Option<u16> {
    Some(match vk {
        0x41..=0x5A => 0x04 + (vk - 0x41),
        0x31..=0x39 => 0x1D + (vk - 0x30),
        0x30 => 0x27,
        0x0D => 0x28,
        0x1B => 0x29,
        0x08 => 0x2A,
        0x09 => 0x2B,
        0x20 => 0x2C,
        0xBD => 0x2D,
        0xBB => 0x2E,
        0xDB => 0x2F,
        0xDD => 0x30,
        0xDC => 0x31,
        0xBA => 0x33,
        0xDE => 0x34,
        0xC0 => 0x35,
        0xBC => 0x36,
        0xBE => 0x37,
        0xBF => 0x38,
        0x14 => 0x39,
        0x70..=0x7B => 0x39 + (vk - 0x6F),
        0x2C => 0x46,
        0x91 => 0x47,
        0x13 => 0x48,
        0x2D => 0x49,
        0x24 => 0x4A,
        0x21 => 0x4B,
        0x2E => 0x4C,
        0x23 => 0x4D,
        0x22 => 0x4E,
        0x27 => 0x4F,
        0x25 => 0x50,
        0x28 => 0x51,
        0x26 => 0x52,
        0x90 => 0x53,
        0x6F => 0x54,
        0x6A => 0x55,
        0x6D => 0x56,
        0x6B => 0x57,
        0x60 => 0x62,
        0x61..=0x69 => 0x58 + (vk - 0x60),
        0x6E => 0x63,
        0xE2 => 0x64,
        0x5D => 0x65,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vk_maps_to_hid_usage() {
        assert_eq!(vk_to_hid(0x41), Some(0x04)); // A
        assert_eq!(vk_to_hid(0x57), Some(0x1A)); // W
        assert_eq!(vk_to_hid(0x31), Some(0x1E)); // 1
        assert_eq!(vk_to_hid(0x70), Some(0x3A)); // F1
        assert_eq!(vk_to_hid(0x26), Some(0x52)); // Up
        assert_eq!(vk_to_hid(0x10), None); // Shift 不映射
    }

    #[test]
    fn chord_bits_cover_ctrl_alt_win() {
        assert_eq!(chord_bit(0x11), Some(1));
        assert_eq!(chord_bit(0xA3), Some(1));
        assert_eq!(chord_bit(0x12), Some(2));
        assert_eq!(chord_bit(0x5B), Some(4));
        assert_eq!(chord_bit(0x10), None);
    }
}
