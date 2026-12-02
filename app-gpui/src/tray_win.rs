//! Native Windows notification-area icon.
//!
//! `gpui-tray` compiles against the current GPUI but its Windows backend fails
//! at `Shell_NotifyIconW(NIM_ADD)`. This module uses the Win32 API directly:
//! a dedicated thread owns a hidden window and a message loop, while menu
//! commands are forwarded to the GPUI app through its event channel.

#![cfg(target_os = "windows")]

use crate::AppEvent;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{OnceLock, mpsc};
use std::time::Duration;
use tokio::sync::mpsc::UnboundedSender;
use windows::Win32::Foundation::{GetLastError, HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
    GetCursorPos, GetMessageW, IDI_APPLICATION, LoadIconW, MF_SEPARATOR, MF_STRING, MSG,
    PostMessageW, PostQuitMessage, RegisterClassW, SetForegroundWindow, TPM_RIGHTBUTTON,
    TrackPopupMenu, TranslateMessage, WM_APP, WM_COMMAND, WM_CONTEXTMENU, WM_DESTROY,
    WM_LBUTTONDBLCLK, WM_LBUTTONUP, WM_NULL, WM_RBUTTONUP, WNDCLASSW,
};
use windows::core::w;

const WM_TRAY: u32 = WM_APP + 1;
const ID_SHOW: usize = 1001;
const ID_QUIT: usize = 1002;
const ID_CHECK_UPDATE: usize = 1003;
const WINDOW_CLASS: windows::core::PCWSTR = w!("VmixUtilityTrayWindow");

static TRAY_TX: OnceLock<UnboundedSender<AppEvent>> = OnceLock::new();
static TRAY_MENU: AtomicIsize = AtomicIsize::new(0);
static TRAY_AVAILABLE: AtomicBool = AtomicBool::new(false);

pub fn available() -> bool {
    TRAY_AVAILABLE.load(Ordering::Relaxed)
}

fn send_show() {
    if let Some(tx) = TRAY_TX.get() {
        let _ = tx.send(AppEvent::ShowWindow);
    }
}

fn send_check_updates() {
    if let Some(tx) = TRAY_TX.get() {
        let _ = tx.send(AppEvent::CheckUpdates);
    }
}

fn send_quit() {
    if let Some(tx) = TRAY_TX.get() {
        let _ = tx.send(AppEvent::QuitApp);
    }
}

unsafe extern "system" fn tray_wndproc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        match message {
            WM_TRAY => {
                let event = (lparam.0 as u32) & 0xFFFF;
                if event == WM_RBUTTONUP || event == WM_CONTEXTMENU {
                    let menu = windows::Win32::UI::WindowsAndMessaging::HMENU(
                        TRAY_MENU.load(Ordering::Relaxed) as *mut _,
                    );
                    let mut point = POINT::default();
                    let _ = GetCursorPos(&mut point);
                    let _ = SetForegroundWindow(hwnd);
                    let _ =
                        TrackPopupMenu(menu, TPM_RIGHTBUTTON, point.x, point.y, None, hwnd, None);
                    let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
                } else if event == WM_LBUTTONUP || event == WM_LBUTTONDBLCLK {
                    send_show();
                }
                LRESULT(0)
            }
            WM_COMMAND => {
                let id = (wparam.0 & 0xFFFF) as usize;
                if id == ID_SHOW {
                    send_show();
                } else if id == ID_CHECK_UPDATE {
                    send_check_updates();
                } else if id == ID_QUIT {
                    send_quit();
                    PostQuitMessage(0);
                }
                LRESULT(0)
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, message, wparam, lparam),
        }
    }
}

fn copy_wide(destination: &mut [u16], source: &str) {
    let encoded: Vec<u16> = source.encode_utf16().collect();
    let count = encoded.len().min(destination.len().saturating_sub(1));
    destination[..count].copy_from_slice(&encoded[..count]);
    destination[count] = 0;
}

fn run_tray(ready: mpsc::SyncSender<bool>) {
    unsafe {
        let instance = match GetModuleHandleW(None) {
            Ok(instance) => instance,
            Err(error) => {
                eprintln!("tray: GetModuleHandleW failed: {error:?}");
                let _ = ready.send(false);
                return;
            }
        };

        let class = WNDCLASSW {
            lpfnWndProc: Some(tray_wndproc),
            hInstance: HINSTANCE(instance.0),
            lpszClassName: WINDOW_CLASS,
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            eprintln!("tray: RegisterClassW failed: {:?}", GetLastError());
            let _ = ready.send(false);
            return;
        }

        let hwnd = match CreateWindowExW(
            Default::default(),
            WINDOW_CLASS,
            w!("vmix-utility tray"),
            Default::default(),
            0,
            0,
            0,
            0,
            None,
            None,
            Some(HINSTANCE(instance.0)),
            None,
        ) {
            Ok(hwnd) => hwnd,
            Err(error) => {
                eprintln!("tray: CreateWindowExW failed: {error:?}");
                let _ = ready.send(false);
                return;
            }
        };

        let menu = match CreatePopupMenu() {
            Ok(menu) => menu,
            Err(_) => {
                let _ = DestroyWindow(hwnd);
                let _ = ready.send(false);
                return;
            }
        };
        let _ = AppendMenuW(menu, MF_STRING, ID_SHOW, w!("Show vmix-utility"));
        let _ = AppendMenuW(menu, MF_STRING, ID_CHECK_UPDATE, w!("Check for updates"));
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(menu, MF_STRING, ID_QUIT, w!("Quit"));
        TRAY_MENU.store(menu.0 as isize, Ordering::Relaxed);

        let icon = match LoadIconW(
            Some(HINSTANCE(instance.0)),
            windows::core::PCWSTR(1 as *const u16),
        )
        .or_else(|_| LoadIconW(None, IDI_APPLICATION))
        {
            Ok(icon) => icon,
            Err(error) => {
                eprintln!("tray: LoadIconW failed: {error:?}");
                let _ = DestroyWindow(hwnd);
                let _ = ready.send(false);
                return;
            }
        };

        let mut data = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: 1,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage: WM_TRAY,
            hIcon: icon,
            ..Default::default()
        };
        copy_wide(&mut data.szTip, "vmix-utility v3");

        if !Shell_NotifyIconW(NIM_ADD, &data).as_bool() {
            eprintln!(
                "tray: Shell_NotifyIconW(NIM_ADD) failed: {:?}",
                GetLastError()
            );
            let _ = DestroyWindow(hwnd);
            let _ = ready.send(false);
            return;
        }

        TRAY_AVAILABLE.store(true, Ordering::Relaxed);
        let _ = ready.send(true);

        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }

        let _ = Shell_NotifyIconW(windows::Win32::UI::Shell::NIM_DELETE, &data);
    }
}

/// Start the tray thread and wait for the native icon to be created.
pub fn start(tx: UnboundedSender<AppEvent>) -> bool {
    if TRAY_TX.set(tx).is_err() {
        return available();
    }

    let (ready_tx, ready_rx) = mpsc::sync_channel(1);
    let spawned = std::thread::Builder::new()
        .name("vmix-utility-tray".to_string())
        .spawn(move || run_tray(ready_tx))
        .is_ok();

    if !spawned {
        return false;
    }

    match ready_rx.recv_timeout(Duration::from_secs(3)) {
        Ok(ok) => {
            TRAY_AVAILABLE.store(ok, Ordering::Relaxed);
            ok
        }
        Err(_) => false,
    }
}
