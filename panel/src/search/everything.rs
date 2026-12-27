//! NeoWindows: files by name from Everything (voidtools), asked through its
//! window messages. `None` when Everything isn't running, so the caller can
//! still ask Windows' index.

use std::cell::RefCell;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, FindWindowW, HWND_MESSAGE, MSG, PM_REMOVE, PeekMessageW,
    RegisterClassExW, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WINDOW_EX_STYLE, WINDOW_STYLE, WM_COPYDATA, WNDCLASSEXW,
};
use windows::core::w;

// everything_ipc.h
const COPYDATA_QUERY2W: usize = 18;
const REQUEST_FULL_PATH_AND_NAME: u32 = 0x4;
const SORT_DATE_MODIFIED_DESCENDING: u32 = 14;
/// Marks the answer as ours.
const REPLY: u32 = 0x4E57;
const WAIT: Duration = Duration::from_millis(1500);

/// Folders full of files nobody looks for by hand, left out before the cut.
const LEFT_OUT: &str = r#"!"C:\Windows\" !"\AppData\" !"\ProgramData\" !"\node_modules\" !"\Library\" !"\.git\" !"\$Recycle.Bin\""#;

thread_local! {
    static ANSWER: RefCell<Option<Vec<u8>>> = const { RefCell::new(None) };
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_COPYDATA {
        // SAFETY: for WM_COPYDATA Windows passes a valid COPYDATASTRUCT whose
        // data is readable for this call.
        let data = unsafe { &*(lparam.0 as *const COPYDATASTRUCT) };
        if data.dwData == REPLY as usize && !data.lpData.is_null() {
            let bytes = unsafe { std::slice::from_raw_parts(data.lpData as *const u8, data.cbData as usize) };
            ANSWER.set(Some(bytes.to_vec()));
            return LRESULT(1);
        }
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

fn number(list: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(list.get(at..at.checked_add(4)?)?.try_into().ok()?))
}

/// The paths in an EVERYTHING_IPC_LIST2 asked for with full path and name.
fn paths(list: &[u8]) -> Vec<String> {
    const HEAD: usize = 20;
    const ITEM: usize = 8;
    let count = number(list, 4).unwrap_or(0) as usize;
    let path = |i: usize| {
        let at = number(list, HEAD + i * ITEM + 4)? as usize;
        let units = number(list, at)? as usize;
        let text = list.get(at + 4..(at + 4).checked_add(units.checked_mul(2)?)?)?;
        let wide: Vec<u16> = text.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        Some(String::from_utf16_lossy(&wide))
    };
    (0..count.min(list.len() / ITEM)).filter_map(path).collect()
}

/// Files whose names have all of `words`, newest first, at most `rows`.
pub fn find(words: &[String], rows: u32) -> Option<Vec<String>> {
    // SAFETY: plain window calls on this thread; the query buffer outlives the
    // send, which returns before it is dropped.
    unsafe {
        let everything = FindWindowW(w!("EVERYTHING_TASKBAR_NOTIFICATION"), None).ok()?;
        let class = w!("NeoWindows.EverythingReply");
        let wc = WNDCLASSEXW { cbSize: size_of::<WNDCLASSEXW>() as u32, lpfnWndProc: Some(wndproc), lpszClassName: class, ..Default::default() };
        // Fails harmlessly after the first time.
        RegisterClassExW(&wc);
        let hwnd = CreateWindowExW(WINDOW_EX_STYLE(0), class, w!(""), WINDOW_STYLE(0), 0, 0, 0, 0, Some(HWND_MESSAGE), None, None, None).ok()?;

        // reply window, reply id, flags, offset, max, wanted, sort; then the text.
        let head = [hwnd.0 as usize as u32, REPLY, 0, 0, rows, REQUEST_FULL_PATH_AND_NAME, SORT_DATE_MODIFIED_DESCENDING];
        let mut query: Vec<u8> = head.iter().flat_map(|n| n.to_le_bytes()).collect();
        let text = format!("{} {LEFT_OUT}", words.join(" "));
        query.extend(text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
        let data = COPYDATASTRUCT { dwData: COPYDATA_QUERY2W, cbData: query.len() as u32, lpData: query.as_mut_ptr().cast() };

        ANSWER.set(None);
        let mut taken = 0usize;
        SendMessageTimeoutW(everything, WM_COPYDATA, WPARAM(hwnd.0 as usize), LPARAM(&data as *const _ as isize), SMTO_ABORTIFHUNG, 1000, Some(&mut taken));
        let until = Instant::now() + WAIT;
        let mut answer = ANSWER.take();
        while answer.is_none() && taken != 0 && Instant::now() < until {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&msg);
            }
            answer = ANSWER.take();
            if answer.is_none() {
                std::thread::sleep(Duration::from_millis(2));
            }
        }
        let _ = DestroyWindow(hwnd);
        answer.map(|list| paths(&list))
    }
}
