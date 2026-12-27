//! NeoWindows: Windows' own right-click menu for a search result, as in
//! Explorer, with the folder and the path on top.

use std::cell::RefCell;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::UI::Shell::{BHID_SFUIObject, CMF_NORMAL, CMINVOKECOMMANDINFO, IContextMenu, IContextMenu3, IShellItem, SHCreateItemFromParsingName};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, MF_SEPARATOR, MF_STRING, SW_SHOWNORMAL, SetForegroundWindow, TPM_NONOTIFY, TPM_RETURNCMD,
    TPM_RIGHTBUTTON, TrackPopupMenu, WM_DRAWITEM, WM_INITMENUPOPUP, WM_MEASUREITEM, WM_MENUCHAR,
};
use windows::core::{HSTRING, Interface, PCSTR};

thread_local! {
    /// The open menu, which fills its submenus when they open.
    static OPEN: RefCell<Option<IContextMenu3>> = const { RefCell::new(None) };
}

const FOLDER: usize = 1;
const COPY: usize = 2;
const LOCKS: usize = 3;
const FIRST: u32 = 100;

/// What was chosen.
pub enum Chosen {
    Nothing,
    /// One of Windows' own, already done.
    Done,
    Folder,
    Copy,
    /// Who is holding it open.
    Locks,
}

/// The menu's own messages, while it is open.
pub fn forward(msg: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
    if !matches!(msg, WM_INITMENUPOPUP | WM_DRAWITEM | WM_MEASUREITEM | WM_MENUCHAR) {
        return None;
    }
    let menu = OPEN.with(|o| o.borrow().clone())?;
    let mut out = LRESULT(0);
    unsafe { menu.HandleMenuMsg2(msg, wparam, lparam, Some(&mut out)) }.ok()?;
    Some(out)
}

/// Shows the menu of `name` (a path or a shell name) at the pointer.
pub fn show(hwnd: HWND, name: &str, is_file: bool) -> Chosen {
    unsafe {
        let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(name), None) else { return Chosen::Nothing };
        let Ok(shell) = item.BindToHandler::<_, IContextMenu>(None, &BHID_SFUIObject) else { return Chosen::Nothing };
        let Ok(menu) = CreatePopupMenu() else { return Chosen::Nothing };
        let mut at = 0;
        if is_file {
            let _ = AppendMenuW(menu, MF_STRING, FOLDER, &HSTRING::from(crate::i18n::tr("Open file location")));
            let _ = AppendMenuW(menu, MF_STRING, COPY, &HSTRING::from(crate::i18n::tr("Copy path")));
            at = 2;
        }
        // Apps go by shell names, which nothing can hold open.
        if std::path::Path::new(name).is_absolute() {
            let _ = AppendMenuW(menu, MF_STRING, LOCKS, &HSTRING::from(crate::i18n::tr("Who is locking it?")));
            at += 1;
        }
        if at > 0 {
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
            at += 1;
        }
        let filled = shell.QueryContextMenu(menu, at, FIRST, 0x7FFF, CMF_NORMAL);
        if filled.is_err() && !is_file {
            let _ = DestroyMenu(menu);
            return Chosen::Nothing;
        }
        OPEN.with(|o| *o.borrow_mut() = shell.cast().ok());
        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        // So the menu closes when clicking elsewhere.
        let _ = SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON, pt.x, pt.y, None, hwnd, None).0 as u32;
        OPEN.with(|o| *o.borrow_mut() = None);
        let chosen = match cmd as usize {
            0 => Chosen::Nothing,
            FOLDER => Chosen::Folder,
            COPY => Chosen::Copy,
            LOCKS => Chosen::Locks,
            _ => {
                let info = CMINVOKECOMMANDINFO {
                    cbSize: size_of::<CMINVOKECOMMANDINFO>() as u32,
                    hwnd,
                    lpVerb: PCSTR((cmd - FIRST) as usize as *const u8),
                    nShow: SW_SHOWNORMAL.0,
                    ..Default::default()
                };
                if let Err(e) = shell.InvokeCommand(&info) {
                    crate::log::debug(&format!("shell menu command: {e}"));
                }
                Chosen::Done
            }
        };
        let _ = DestroyMenu(menu);
        chosen
    }
}

