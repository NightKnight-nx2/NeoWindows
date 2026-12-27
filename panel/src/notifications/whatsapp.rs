//! NeoWindows: "go to the chat" and "reply" for WhatsApp's notifications.
//! Windows keeps each toast as it was sent; WhatsApp's holds what its own
//! buttons send back, and that goes to WhatsApp the way Windows sends it.

use std::ffi::{c_char, c_void};

use windows::Win32::System::Com::{CLSCTX_LOCAL_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize};
use windows::Win32::UI::Notifications::{INotificationActivationCallback, NOTIFICATION_USER_INPUT_DATA};
use windows::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};
use windows::core::{GUID, HSTRING, PCWSTR};

use super::store::NotifItem;
use super::toast_xml::{Toast, is_of, parse};

/// From WhatsApp's manifest: who answers its toasts.
const ACTIVATOR: GUID = GUID::from_u128(0xbebd6a5e_1b14_4a57_a195_c772d28b6d15);

pub fn is_whatsapp(aumid: &str) -> bool {
    aumid.contains("WhatsAppDesktop")
}

#[link(name = "winsqlite3", kind = "raw-dylib")]
unsafe extern "system" {
    fn sqlite3_open_v2(path: *const c_char, db: *mut *mut c_void, flags: i32, vfs: *const c_char) -> i32;
    fn sqlite3_prepare_v2(db: *mut c_void, sql: *const c_char, n: i32, st: *mut *mut c_void, tail: *mut *const c_char) -> i32;
    fn sqlite3_bind_text(st: *mut c_void, i: i32, v: *const c_char, n: i32, keep: isize) -> i32;
    fn sqlite3_bind_int64(st: *mut c_void, i: i32, v: i64) -> i32;
    fn sqlite3_step(st: *mut c_void) -> i32;
    fn sqlite3_column_blob(st: *mut c_void, i: i32) -> *const u8;
    fn sqlite3_column_bytes(st: *mut c_void, i: i32) -> i32;
    fn sqlite3_finalize(st: *mut c_void) -> i32;
    fn sqlite3_close(db: *mut c_void) -> i32;
}

/// The stored toasts of the app, the one with the item's number first.
fn payloads(aumid: &str, id: u32) -> Vec<String> {
    const SQL: &[u8] = b"select n.Payload from Notification n join NotificationHandler h on h.RecordId = n.HandlerId \
        where h.PrimaryId = ?1 and n.Type = 'toast' order by n.Id = ?2 desc, n.ArrivalTime desc limit 30\0";
    let mut out = Vec::new();
    let Ok(local) = std::env::var("LOCALAPPDATA") else { return out };
    let path = format!("{local}\\Microsoft\\Windows\\Notifications\\wpndatabase.db\0");
    unsafe {
        let (mut db, mut st) = (std::ptr::null_mut(), std::ptr::null_mut());
        // 1: read only.
        if sqlite3_open_v2(path.as_ptr().cast(), &mut db, 1, std::ptr::null()) == 0
            && sqlite3_prepare_v2(db, SQL.as_ptr().cast(), -1, &mut st, std::ptr::null_mut()) == 0
        {
            // 0: the text outlives the statement.
            sqlite3_bind_text(st, 1, aumid.as_ptr().cast(), aumid.len() as i32, 0);
            sqlite3_bind_int64(st, 2, i64::from(id));
            // 100: a row.
            while sqlite3_step(st) == 100 {
                let p = sqlite3_column_blob(st, 0);
                let n = sqlite3_column_bytes(st, 0).max(0) as usize;
                if !p.is_null() {
                    out.push(String::from_utf8_lossy(std::slice::from_raw_parts(p, n)).into_owned());
                }
            }
        }
        sqlite3_finalize(st);
        sqlite3_close(db);
    }
    out
}

pub fn toast_of(it: &NotifItem) -> Option<Toast> {
    payloads(&it.aumid, it.id).iter().filter_map(|x| parse(x)).find(|t| is_of(t, &it.title, &it.body))
}

fn activate(aumid: &str, args: &str, input: Option<(&str, &str)>) -> windows::core::Result<()> {
    let (aumid, args) = (HSTRING::from(aumid), HSTRING::from(args));
    let input = input.map(|(k, v)| (HSTRING::from(k), HSTRING::from(v)));
    // A thread of its own, so the island's apartment doesn't matter.
    let done = std::thread::spawn(move || unsafe {
        let com = CoInitializeEx(None, COINIT_MULTITHREADED);
        let r = CoCreateInstance::<_, INotificationActivationCallback>(&ACTIVATOR, None, CLSCTX_LOCAL_SERVER).and_then(|c| {
            let data: Vec<NOTIFICATION_USER_INPUT_DATA> =
                input.iter().map(|(k, v)| NOTIFICATION_USER_INPUT_DATA { Key: PCWSTR(k.as_ptr()), Value: PCWSTR(v.as_ptr()) }).collect();
            c.Activate(&aumid, &args, &data)
        });
        if com.is_ok() {
            CoUninitialize();
        }
        r
    });
    done.join().unwrap_or_else(|_| Err(windows::core::Error::from(windows::Win32::Foundation::E_FAIL)))
}

/// Opens the chat the toast is about. False: it couldn't.
pub fn go_to_chat(aumid: &str, t: &Toast) -> bool {
    unsafe {
        // WhatsApp may come to the front.
        let _ = AllowSetForegroundWindow(ASFW_ANY);
    }
    activate(aumid, &t.launch, None).inspect_err(|e| crate::log::debug(&format!("whatsapp open: {e}"))).is_ok()
}

/// Sends `text` to the toast's chat. False: it wasn't sent.
pub fn reply(aumid: &str, t: &Toast, text: &str) -> bool {
    let Some((args, key)) = &t.reply else { return false };
    activate(aumid, args, Some((key, text))).inspect_err(|e| crate::log::debug(&format!("whatsapp reply: {e}"))).is_ok()
}
