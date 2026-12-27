//! NeoWindows: which programs hold a file open, asked from Windows' Restart
//! Manager. Runs as its own short process (`--who-locks <paths>`), so the
//! dialog never stops the island.

use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{CloseHandle, ERROR_MORE_DATA, ERROR_SUCCESS, FILETIME};
use windows::Win32::System::RestartManager::{
    RM_PROCESS_INFO, RmCritical, RmEndSession, RmExplorer, RmGetList, RmRegisterResources, RmService, RmStartSession,
};
use windows::Win32::System::Threading::{GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE, TerminateProcess};
use windows::Win32::UI::WindowsAndMessaging::{
    IDYES, MB_DEFBUTTON2, MB_ICONINFORMATION, MB_ICONWARNING, MB_OK, MB_SETFOREGROUND, MB_TOPMOST, MB_YESNO, MESSAGEBOX_STYLE, MessageBoxW,
};
use windows::core::{HSTRING, PCWSTR, PWSTR};

use crate::i18n::{tr, trf};

pub const FLAG: &str = "--who-locks";
/// No more files of a folder are looked at.
const MOST: usize = 10_000;
/// No more names are written in the dialog.
const SHOWN: usize = 15;

struct Holder {
    name: String,
    pid: u32,
    started: FILETIME,
    /// Windows' own, Explorer or a service: never closed from here.
    kept: bool,
}

/// The files to ask about, and whether some were left out.
fn files_of(paths: &[String]) -> (Vec<PathBuf>, bool) {
    let mut files = Vec::new();
    let mut folders = Vec::new();
    for p in paths.iter().map(Path::new) {
        if p.is_dir() { folders.push(p.to_path_buf()) } else { files.push(p.to_path_buf()) }
    }
    while let Some(dir) = folders.pop() {
        let Ok(inside) = std::fs::read_dir(&dir) else { continue };
        for entry in inside.flatten() {
            if files.len() >= MOST {
                return (files, true);
            }
            // Links aren't followed: they can lead anywhere, or in a circle.
            match entry.file_type() {
                Ok(t) if t.is_dir() => folders.push(entry.path()),
                Ok(t) if t.is_file() => files.push(entry.path()),
                _ => {}
            }
        }
    }
    (files, false)
}

fn holders(files: &[PathBuf]) -> Result<Vec<Holder>, String> {
    if files.is_empty() {
        return Ok(Vec::new());
    }
    let names: Vec<HSTRING> = files.iter().map(|f| HSTRING::from(f.as_path())).collect();
    let pointers: Vec<PCWSTR> = names.iter().map(|n| PCWSTR(n.as_ptr())).collect();
    let mut session = 0u32;
    // The session's key, filled by Windows: 32 characters and the end.
    let mut key = [0u16; 33];
    unsafe {
        let e = RmStartSession(&mut session, None, PWSTR(key.as_mut_ptr()));
        if e != ERROR_SUCCESS {
            return Err(format!("RmStartSession {}", e.0));
        }
        let found = (|| {
            let e = RmRegisterResources(session, Some(&pointers), None, None);
            if e != ERROR_SUCCESS {
                return Err(format!("RmRegisterResources {}", e.0));
            }
            let (mut needed, mut count, mut reboot) = (0u32, 0u32, 0u32);
            let mut list: Vec<RM_PROCESS_INFO> = Vec::new();
            // The list can grow between the two calls.
            for _ in 0..5 {
                let room = (!list.is_empty()).then(|| list.as_mut_ptr());
                let e = RmGetList(session, &mut needed, &mut count, room, &mut reboot);
                if e == ERROR_SUCCESS {
                    list.truncate(count as usize);
                    return Ok(list);
                }
                if e != ERROR_MORE_DATA {
                    return Err(format!("RmGetList {}", e.0));
                }
                count = needed + 4;
                list = vec![RM_PROCESS_INFO::default(); count as usize];
            }
            Err("RmGetList".to_string())
        })();
        let _ = RmEndSession(session);
        Ok(found?
            .iter()
            .filter(|i| i.Process.dwProcessId != std::process::id())
            .map(|i| {
                let end = i.strAppName.iter().position(|&c| c == 0).unwrap_or(i.strAppName.len());
                Holder {
                    name: String::from_utf16_lossy(&i.strAppName[..end]),
                    pid: i.Process.dwProcessId,
                    started: i.Process.ProcessStartTime,
                    kept: [RmCritical, RmExplorer, RmService].contains(&i.ApplicationType),
                }
            })
            .collect())
    }
}

/// Ends the process, if the number still means the one that was found.
fn close(h: &Holder) -> bool {
    unsafe {
        let Ok(process) = OpenProcess(PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION, false, h.pid) else { return false };
        let (mut made, mut left, mut kernel, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
        let same = GetProcessTimes(process, &mut made, &mut left, &mut kernel, &mut user).is_ok()
            && (made.dwLowDateTime, made.dwHighDateTime) == (h.started.dwLowDateTime, h.started.dwHighDateTime);
        let done = same && TerminateProcess(process, 1).is_ok();
        let _ = CloseHandle(process);
        done
    }
}

fn say(text: &str, style: MESSAGEBOX_STYLE) -> bool {
    let title = HSTRING::from(tr("Who is using it?"));
    unsafe { MessageBoxW(None, &HSTRING::from(text), &title, style | MB_SETFOREGROUND | MB_TOPMOST) == IDYES }
}

/// Looks, tells, and closes them if asked to.
pub fn run(paths: &[String]) {
    let (files, cut) = files_of(paths);
    let found = match holders(&files) {
        Ok(found) => found,
        Err(e) => {
            say(&trf("It couldn't be checked: {}", &[&e]), MB_OK | MB_ICONWARNING);
            return;
        }
    };
    let what = paths.join("\n");
    let note = if cut { format!("\n\n{}", trf("Only the first {} files in the folder were checked.", &[&MOST])) } else { String::new() };
    if found.is_empty() {
        let mut text = format!("{what}\n\n{}", tr("Nothing is holding it open."));
        if paths.iter().any(|p| Path::new(p).is_dir()) {
            text = format!("{text}\n{}", tr("A program that has only the folder itself open can't be seen this way."));
        }
        say(&format!("{text}{note}"), MB_OK | MB_ICONINFORMATION);
        return;
    }
    let mut lines: Vec<String> = found.iter().take(SHOWN).map(|h| format!("•  {} (PID {})", h.name, h.pid)).collect();
    if found.len() > SHOWN {
        lines.push(trf("+{} more", &[&(found.len() - SHOWN)]));
    }
    let list = format!("{what}\n\n{}\n{}", tr("These are holding it open:"), lines.join("\n"));
    let closable: Vec<&Holder> = found.iter().filter(|h| !h.kept).collect();
    let mut list = list;
    if closable.len() < found.len() {
        list = format!("{list}\n\n{}", tr("Windows, Explorer and services are left alone."));
    }
    if closable.is_empty() {
        say(&format!("{list}{note}"), MB_OK | MB_ICONINFORMATION);
        return;
    }
    let ask = tr("Close them? Unsaved work in them is lost.");
    if !say(&format!("{list}\n\n{ask}{note}"), MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2) {
        return;
    }
    let stayed = closable.iter().filter(|h| !close(h)).count();
    if stayed == 0 {
        say(tr("Closed."), MB_OK | MB_ICONINFORMATION);
    } else {
        say(&trf("{} couldn't be closed (it may be running as administrator).", &[&stayed]), MB_OK | MB_ICONWARNING);
    }
}

/// Asks in a process of its own.
pub fn open(paths: &[String]) {
    let started = std::env::current_exe().and_then(|exe| std::process::Command::new(exe).arg(FLAG).args(paths).spawn());
    if let Err(e) = started {
        crate::log::debug(&format!("who locks: {e}"));
    }
}
