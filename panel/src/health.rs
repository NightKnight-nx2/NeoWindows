//! NeoWindows: the Health tab. Battery wear, the SSD's own health log and the
//! memory. Read once each time the tab is opened, on a thread of its own:
//! nothing is measured in the background, and none of it needs administrator.

use std::os::windows::process::CommandExt;

use windows::Win32::Foundation::CloseHandle;
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, GetDiskFreeSpaceExW, OPEN_EXISTING,
};
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::System::SystemInformation::{GetSystemFirmwareTable, GlobalMemoryStatusEx, MEMORYSTATUSEX, RSMB};
use windows::core::{HSTRING, w};

use crate::events::{AppEvent, EventSender};
use crate::i18n::{tr, trf};
use crate::layout::RectF;
use crate::panels::{Ctx, Panel, PanelId};
use crate::taskmgr::panel::{C_HOT, faint};
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::{Align, Painter, TextStyle};

const NO_WINDOW: u32 = 0x0800_0000;
const GAP: f32 = 6.0;
const PAD: f32 = 10.0;
const LINE_H: f32 = 16.0;
const IOCTL_STORAGE_QUERY_PROPERTY: u32 = 0x002D_1400;
const BUS_NVME: u32 = 17;

#[derive(Clone, Debug, PartialEq)]
pub struct Battery {
    /// What it held new, and what it holds now, in mWh.
    design: u64,
    full: u64,
    cycles: Option<u32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SsdLog {
    warning: bool,
    temp_c: i32,
    /// How much of the rated writing is used up.
    used: u8,
    written_tb: f64,
    hours: u64,
    media_errors: u64,
}

#[derive(Clone, Debug)]
pub struct Drive {
    name: String,
    log: Option<SsdLog>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Module {
    mb: u64,
    /// MT/s it runs at, 0 when not said.
    speed: u16,
    maker: String,
}

#[derive(Clone, Debug)]
pub struct Report {
    battery: Option<Battery>,
    drive: Option<Drive>,
    /// Free and whole size of the system drive.
    space: Option<(u64, u64)>,
    /// Used and whole memory.
    memory: Option<(u64, u64)>,
    modules: Vec<Module>,
    /// Windows' last memory test: found nothing wrong, and its day.
    test: Option<(bool, String)>,
}

// ---- Reading what the machine says ----

fn number_in(xml: &str, tag: &str) -> Option<u64> {
    let from = xml.find(&format!("<{tag}>"))? + tag.len() + 2;
    xml[from..].split('<').next()?.trim().parse().ok()
}

/// From `powercfg /batteryreport /xml`; the first battery.
fn parse_battery(xml: &str) -> Option<Battery> {
    let design = number_in(xml, "DesignCapacity").filter(|&d| d > 0)?;
    let full = number_in(xml, "FullChargeCapacity").filter(|&f| f > 0)?;
    let cycles = number_in(xml, "CycleCount").filter(|&c| c > 0).map(|c| c as u32);
    Some(Battery { design, full, cycles })
}

/// The NVMe SMART / health page (log 02h).
fn parse_log(d: &[u8]) -> Option<SsdLog> {
    let wide = |at: usize| d.get(at..at + 16).map(|b| u128::from_le_bytes(b.try_into().unwrap_or_default()));
    let kelvin = u16::from_le_bytes([*d.get(1)?, *d.get(2)?]);
    if kelvin == 0 {
        return None;
    }
    Some(SsdLog {
        warning: *d.first()? != 0,
        temp_c: i32::from(kelvin) - 273,
        used: *d.get(5)?,
        // One unit is a thousand 512-byte blocks.
        written_tb: wide(48)? as f64 * 512_000.0 / 1e12,
        hours: wide(128)? as u64,
        media_errors: wide(160)? as u64,
    })
}

/// The memory modules in a raw SMBIOS table (structures of type 17).
fn parse_modules(table: &[u8]) -> Vec<Module> {
    let mut out = Vec::new();
    let mut at = 0;
    while at + 4 <= table.len() {
        let (kind, len) = (table[at], table[at + 1] as usize);
        if len < 4 || at + len > table.len() || kind == 127 {
            break;
        }
        let body = &table[at..at + len];
        // The structure's strings follow it, ended by an empty one.
        let mut end = at + len;
        while end + 1 < table.len() && (table[end] != 0 || table[end + 1] != 0) {
            end += 1;
        }
        let strings: Vec<&[u8]> = table[(at + len).min(end)..end].split(|&c| c == 0).collect();
        let word = |i: usize| body.get(i..i + 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]));
        if kind == 17 {
            let size = word(0x0C);
            let mb = match size {
                0 | 0xFFFF => 0,
                0x7FFF => body.get(0x1C..0x20).map_or(0, |b| u64::from(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))),
                s if s & 0x8000 != 0 => u64::from(s & 0x7FFF) / 1024,
                s => u64::from(s),
            };
            if mb > 0 {
                let maker = body
                    .get(0x17)
                    .and_then(|&i| strings.get(usize::from(i).checked_sub(1)?))
                    .map_or_else(String::new, |s| String::from_utf8_lossy(s).trim().to_string());
                let speed = Some(word(0x20)).filter(|&s| s != 0).unwrap_or_else(|| word(0x15));
                out.push(Module { mb, speed, maker });
            }
        }
        at = end + 2;
    }
    out
}

/// The newest result of Windows Memory Diagnostic, from `wevtutil`'s XML.
fn parse_test(xml: &str) -> Option<(bool, String)> {
    let rest = &xml[xml.find("<EventID")?..];
    let id: u32 = rest[rest.find('>')? + 1..].split('<').next()?.trim().parse().ok()?;
    let fine = match id {
        1101 | 1201 => true,
        1102 | 1202 => false,
        _ => return None,
    };
    let day = xml.split("SystemTime=").nth(1).map_or_else(String::new, |s| s.chars().skip(1).take(10).collect());
    Some((fine, day))
}

fn output(program: &str, args: &[&str]) -> Option<String> {
    let out = std::process::Command::new(program).args(args).creation_flags(NO_WINDOW).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

fn battery() -> Option<Battery> {
    let file = std::env::temp_dir().join(format!("neowindows-battery-{}.xml", std::process::id()));
    output("powercfg.exe", &["/batteryreport", "/xml", "/output", &file.to_string_lossy()])?;
    let xml = std::fs::read_to_string(&file).ok();
    let _ = std::fs::remove_file(&file);
    parse_battery(&xml?)
}

/// One storage property query on an open drive.
fn query(drive: windows::Win32::Foundation::HANDLE, ask: &[u8], answer: &mut [u8]) -> bool {
    let mut got = 0u32;
    unsafe {
        DeviceIoControl(
            drive,
            IOCTL_STORAGE_QUERY_PROPERTY,
            Some(ask.as_ptr().cast()),
            ask.len() as u32,
            Some(answer.as_mut_ptr().cast()),
            answer.len() as u32,
            Some(&mut got),
            None,
        )
        .is_ok()
    }
}

/// The first NVMe drive, else the first drive there is.
fn drive() -> Option<Drive> {
    let mut first = None;
    for n in 0..8 {
        // No access asked for: enough to query it, without administrator.
        let path = HSTRING::from(format!(r"\\.\PhysicalDrive{n}"));
        let opened = unsafe { CreateFileW(&path, 0, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, FILE_FLAGS_AND_ATTRIBUTES(0), None) };
        let Ok(handle) = opened else { continue };
        let found = read_drive(handle);
        unsafe {
            let _ = CloseHandle(handle);
        }
        match found {
            Some((BUS_NVME, d)) => return Some(d),
            Some((_, d)) => first = first.or(Some(d)),
            None => {}
        }
    }
    first
}

fn read_drive(handle: windows::Win32::Foundation::HANDLE) -> Option<(u32, Drive)> {
    // STORAGE_PROPERTY_QUERY: the device's own description.
    let mut about = [0u8; 1024];
    if !query(handle, &[0u8; 12], &mut about) {
        return None;
    }
    let long = |at: usize| u32::from_le_bytes([about[at], about[at + 1], about[at + 2], about[at + 3]]);
    let (product, bus) = (long(16) as usize, long(28));
    let name = about.get(product..).filter(|_| product > 0).map_or_else(String::new, |s| {
        String::from_utf8_lossy(s.split(|&c| c == 0).next().unwrap_or_default()).trim().to_string()
    });
    let log = (bus == BUS_NVME).then(|| health_log(handle)).flatten();
    Some((bus, Drive { name, log }))
}

fn health_log(handle: windows::Win32::Foundation::HANDLE) -> Option<SsdLog> {
    // StorageDeviceProtocolSpecificProperty, then STORAGE_PROTOCOL_SPECIFIC_DATA:
    // NVMe, a log page, page 2, its 512 bytes right after these ten numbers.
    let ask: Vec<u8> = [50u32, 0, 3, 2, 2, 0, 40, 512, 0, 0, 0, 0].iter().flat_map(|n| n.to_le_bytes()).collect();
    let mut room = vec![0u8; 8 + 40 + 512];
    room[..ask.len()].copy_from_slice(&ask);
    let mut answer = vec![0u8; room.len()];
    if !query(handle, &room, &mut answer) {
        return None;
    }
    parse_log(&answer[48..])
}

fn space() -> Option<(u64, u64)> {
    let (mut free, mut whole) = (0u64, 0u64);
    unsafe { GetDiskFreeSpaceExW(w!("C:\\"), Some(&mut free), Some(&mut whole), None) }.ok()?;
    Some((free, whole))
}

fn memory() -> Option<(u64, u64)> {
    let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    unsafe { GlobalMemoryStatusEx(&mut m) }.ok()?;
    Some((m.ullTotalPhys - m.ullAvailPhys, m.ullTotalPhys))
}

fn modules() -> Vec<Module> {
    unsafe {
        let size = GetSystemFirmwareTable(RSMB, 0, None);
        let mut raw = vec![0u8; size as usize];
        if size < 8 || GetSystemFirmwareTable(RSMB, 0, Some(&mut raw)) != size {
            return Vec::new();
        }
        // Eight bytes of RawSMBIOSData come before the table.
        parse_modules(&raw[8..])
    }
}

fn read() -> Report {
    let test = output(
        "wevtutil.exe",
        &["qe", "System", "/q:*[System[Provider[@Name='Microsoft-Windows-MemoryDiagnostics-Results']]]", "/c:1", "/rd:true", "/f:xml"],
    );
    Report {
        battery: battery(),
        drive: drive(),
        space: space(),
        memory: memory(),
        modules: modules(),
        test: test.as_deref().and_then(parse_test),
    }
}

// ---- The tab ----

#[derive(Default)]
pub struct HealthPanel {
    report: Option<Report>,
    reading: bool,
}

fn gb(bytes: u64) -> String {
    format!("{:.1}", bytes as f64 / f64::from(1u32 << 30))
}

/// A card: its name, one big number with what it means, and lines under it.
/// A line marked true is a warning.
fn card(p: &mut Painter, r: RectF, title: &str, big: &str, meaning: &str, lines: &[(String, bool)]) {
    let theme = p.theme.clone();
    p.round_rect(r, 12.0, faint(theme.text, 0x10));
    let inner = RectF { x: r.x + PAD, w: r.w - 2.0 * PAD, ..r };
    let small = TextStyle { size: 11.0, color: theme.subtext, ..TextStyle::default() };
    p.text(title, RectF { y: r.y + 8.0, h: LINE_H, ..inner }, &TextStyle { weight: 700, ..small.clone() });
    p.text(big, RectF { y: r.y + 26.0, h: 28.0, ..inner }, &TextStyle { size: 22.0, weight: 700, color: theme.text, ..TextStyle::default() });
    p.text(meaning, RectF { y: r.y + 54.0, h: LINE_H, ..inner }, &small);
    let mut y = r.y + 54.0 + LINE_H + 6.0;
    for (text, warns) in lines {
        if y + LINE_H > r.y + r.h - 4.0 {
            break;
        }
        let color = if *warns { C_HOT } else { theme.text };
        p.text(text, RectF { y, h: LINE_H, ..inner }, &TextStyle { color, ..small.clone() });
        y += LINE_H;
    }
}

impl Panel for HealthPanel {
    fn id(&self) -> PanelId {
        PanelId::Health
    }

    fn on_open(&mut self, ctx: &mut Ctx) {
        if self.reading {
            return;
        }
        self.reading = true;
        let tx: EventSender = ctx.tx.clone();
        std::thread::spawn(move || tx.send(AppEvent::Health(read())));
    }

    fn on_close(&mut self, _ctx: &mut Ctx) {}

    fn draw(&mut self, p: &mut Painter, area: RectF, _hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let Some(r) = self.report.as_ref() else {
            let st = TextStyle { size: 13.0, color: theme.subtext, align: Align::Center, ..TextStyle::default() };
            p.text(tr("Measuring…"), area, &st);
            return;
        };
        let w = (area.w - 2.0 * GAP) / 3.0;
        let at = |i: f32| RectF { x: area.x + i * (w + GAP), w, ..area };
        let none = || "—".to_string();

        let mut lines = Vec::new();
        let big = match &r.battery {
            Some(b) => {
                lines.push((format!("{:.1} / {:.1} Wh", b.full as f64 / 1000.0, b.design as f64 / 1000.0), false));
                if let Some(c) = b.cycles {
                    lines.push((trf("{} charge cycles", &[&c]), false));
                }
                format!("{:.0}%", (b.full as f64 * 100.0 / b.design as f64).min(100.0))
            }
            None => none(),
        };
        if let Some((pct, charging)) = crate::controls::system::battery() {
            let now = if charging { format!("{pct}% ⚡") } else { format!("{pct}%") };
            lines.push((trf("Charge now: {}", &[&now]), false));
        }
        card(p, at(0.0), tr("BATTERY"), &big, tr("of its new capacity"), &lines);

        let mut lines = Vec::new();
        let mut big = none();
        if let Some(d) = &r.drive {
            lines.push((d.name.clone(), false));
            match &d.log {
                Some(l) => {
                    big = format!("{}%", 100u8.saturating_sub(l.used));
                    lines.push((trf("Temperature: {}", &[&format!("{}°C", l.temp_c)]), l.temp_c >= 70));
                    lines.push((trf("Written: {} TB", &[&format!("{:.1}", l.written_tb)]), false));
                    lines.push((trf("Powered on: {} h", &[&l.hours]), false));
                    if l.warning || l.media_errors > 0 {
                        lines.insert(1, (tr("The drive reports a problem").to_string(), true));
                    }
                }
                None => lines.push((tr("Its health can't be read").to_string(), false)),
            }
        }
        if let Some((free, whole)) = r.space {
            lines.push((trf("C: {} of {} GB free", &[&gb(free), &gb(whole)]), free < whole / 10));
        }
        card(p, at(1.0), "SSD", &big, tr("life left"), &lines);

        let mut lines = Vec::new();
        let big = match r.memory {
            Some((used, whole)) if whole > 0 => {
                lines.push((format!("{} / {} GB", gb(used), gb(whole)), false));
                format!("{}%", used * 100 / whole)
            }
            _ => none(),
        };
        if let Some(m) = r.modules.first() {
            let same = r.modules.iter().all(|x| x.mb == m.mb);
            let sizes = if same {
                format!("{} × {} GB", r.modules.len(), m.mb / 1024)
            } else {
                r.modules.iter().map(|x| format!("{} GB", x.mb / 1024)).collect::<Vec<_>>().join(" + ")
            };
            lines.push((if m.speed > 0 { format!("{sizes} · {} MT/s", m.speed) } else { sizes }, false));
            if !m.maker.is_empty() {
                lines.push((m.maker.clone(), false));
            }
        }
        lines.push(match &r.test {
            Some((true, day)) => (trf("Memory test: no errors ({})", &[day]), false),
            Some((false, day)) => (trf("Memory test: errors ({})", &[day]), true),
            None => (tr("No memory test on record").to_string(), false),
        });
        card(p, at(2.0), "RAM", &big, tr("in use"), &lines);
    }

    fn on_action(&mut self, _a: &Action, _ctx: &mut Ctx) -> bool {
        false
    }

    fn on_event(&mut self, e: &AppEvent, _ctx: &mut Ctx) -> bool {
        match e {
            AppEvent::Health(report) => {
                self.report = Some(report.clone());
                self.reading = false;
                true
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_battery_report_gives_its_wear() {
        let xml = "<Battery><DesignCapacity>70070</DesignCapacity><FullChargeCapacity>56471</FullChargeCapacity><CycleCount>152</CycleCount></Battery>";
        assert_eq!(parse_battery(xml), Some(Battery { design: 70070, full: 56471, cycles: Some(152) }));
        assert_eq!(parse_battery("<Batteries/>"), None);
    }

    #[test]
    fn a_health_page_is_read() {
        let mut d = [0u8; 512];
        d[1..3].copy_from_slice(&311u16.to_le_bytes());
        d[5] = 3;
        d[48..56].copy_from_slice(&2_000_000u64.to_le_bytes());
        d[128..136].copy_from_slice(&900u64.to_le_bytes());
        let l = parse_log(&d).unwrap();
        assert_eq!((l.temp_c, l.used, l.hours, l.warning, l.media_errors), (38, 3, 900, false, 0));
        assert!((l.written_tb - 1.024).abs() < 1e-9);
        assert_eq!(parse_log(&[0; 512]), None);
    }

    #[test]
    fn memory_modules_are_found() {
        let mut m = vec![0u8; 0x22];
        (m[0], m[1]) = (17, 0x22);
        m[0x0C..0x0E].copy_from_slice(&8192u16.to_le_bytes());
        m[0x17] = 1;
        m[0x20..0x22].copy_from_slice(&5200u16.to_le_bytes());
        m.extend_from_slice(b"Samsung\0\0");
        m.extend_from_slice(&[127, 4, 0, 0, 0, 0]);
        assert_eq!(parse_modules(&m), [Module { mb: 8192, speed: 5200, maker: "Samsung".into() }]);
        assert!(parse_modules(&[17, 200]).is_empty());
    }

    #[test]
    fn the_last_memory_test_is_told() {
        let xml = "<Event><System><EventID Qualifiers='0'>1201</EventID><TimeCreated SystemTime='2026-11-02T08:00:00Z'/></System></Event>";
        assert_eq!(parse_test(xml), Some((true, "2026-11-02".into())));
        assert_eq!(parse_test(""), None);
    }
}
