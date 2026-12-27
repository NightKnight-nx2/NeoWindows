//! NeoWindows: the NeoCyber tab. Status, on/off, retry, strategy and log.
//! NeoCyber's folder is for administrators only, so a small SYSTEM task
//! (neocyber-panel-kur.bat) writes a summary the panel can read, and the
//! buttons run an admin script behind Windows' own consent prompt.

use std::os::windows::process::CommandExt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde::Deserialize;
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{SW_HIDE, SW_SHOWNORMAL};
use windows::core::{HSTRING, PCWSTR, w};

use crate::events::{AppEvent, EventSender};
use crate::i18n::tr;
use crate::layout::RectF;
use crate::panels::{Ctx, Panel, PanelId};
use crate::taskmgr::panel::faint;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::{Align, Painter, TextStyle};

const SUMMARY: &str = r"C:\ProgramData\NeoWindows\neocyber.json";
const SCRIPT: &str = r"C:\Program Files\NeoWindows\neocyber-islem.ps1";
/// NeoCyber's own folder: there once it is installed.
const HOME: &str = r"C:\ProgramData\NeoCyber";
const REPO: &str = "https://github.com/NightKnight-nx2/neocyber";
const HOSTS: [(&str, &str); 3] =
    [("Discord", "https://discord.com/"), ("YouTube", "https://www.youtube.com/"), ("Steam", "https://store.steampowered.com/")];
const NO_WINDOW: u32 = 0x0800_0000;
const PILL_H: f32 = 22.0;
const LINE_H: f32 = 15.0;

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Summary {
    guncel: String,
    durum: String,
    strateji: String,
    dns: bool,
    log: Vec<String>,
}

#[derive(Clone, Debug)]
pub enum Update {
    Status { winws: bool, summary: Option<Summary> },
    Test(Vec<bool>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NeoAction {
    Off,
    On,
    Retry,
    Test,
    /// Open NeoCyber's page, where it can be downloaded.
    Get,
}

#[derive(Default)]
pub struct NeoCyberPanel {
    stop: Option<Arc<AtomicBool>>,
    winws: bool,
    summary: Option<Summary>,
    seen: bool,
    installed: bool,
    test: Option<Vec<bool>>,
    testing: bool,
}

fn running(name: &str) -> bool {
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return false };
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut ok = Process32FirstW(snap, &mut e).is_ok();
        let mut found = false;
        while ok && !found {
            let len = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
            found = String::from_utf16_lossy(&e.szExeFile[..len]).eq_ignore_ascii_case(name);
            ok = Process32NextW(snap, &mut e).is_ok();
        }
        let _ = CloseHandle(snap);
        found
    }
}

/// PowerShell writes a byte-order mark in front of the JSON.
fn parse(text: &str) -> Option<Summary> {
    serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
}

fn test(tx: EventSender) {
    std::thread::spawn(move || {
        let children: Vec<_> = HOSTS
            .iter()
            .map(|(_, url)| {
                std::process::Command::new("curl.exe")
                    .args(["-s", "-o", "NUL", "-m", "7", "--ssl-no-revoke", "-w", "%{http_code}", url])
                    .stdout(std::process::Stdio::piped())
                    .creation_flags(NO_WINDOW)
                    .spawn()
            })
            .collect();
        let ok = children
            .into_iter()
            .map(|c| {
                let out = c.and_then(|c| c.wait_with_output());
                // 000 means no answer at all.
                out.is_ok_and(|o| matches!(o.stdout.first(), Some(b'1'..=b'5')))
            })
            .collect();
        tx.send(AppEvent::NeoCyber(Update::Test(ok)));
    });
}

/// Runs the admin script; Windows asks the user first.
fn run(what: &'static str, show: bool) {
    std::thread::spawn(move || {
        let args = HSTRING::from(format!("-NoProfile -ExecutionPolicy Bypass -File \"{SCRIPT}\" -Islem {what}"));
        let show = if show { SW_SHOWNORMAL } else { SW_HIDE };
        unsafe {
            ShellExecuteW(None, w!("runas"), w!("powershell.exe"), PCWSTR(args.as_ptr()), PCWSTR::null(), show);
        }
    });
}

fn pill(p: &mut Painter, right: &mut f32, y: f32, name: &str, action: NeoAction, hits: &mut Vec<HitRegion>) {
    let theme = p.theme.clone();
    let measure = TextStyle { size: 11.0, weight: 600, ..TextStyle::default() };
    let w = p.text_width(name, &measure).ceil() + 20.0;
    let r = RectF { x: *right - w, y, w, h: PILL_H };
    p.round_rect(r, PILL_H / 2.0, faint(theme.text, 0x14));
    p.text(name, r, &TextStyle { color: theme.text, align: Align::Center, ..measure });
    hits.push(HitRegion { rect: r, action: Action::Neo(action), drag: false });
    *right -= w + 6.0;
}

impl Panel for NeoCyberPanel {
    fn id(&self) -> PanelId {
        PanelId::NeoCyber
    }

    fn on_open(&mut self, ctx: &mut Ctx) {
        if self.stop.is_some() {
            return;
        }
        self.installed = std::path::Path::new(HOME).exists();
        if !self.installed {
            return;
        }
        let stop = Arc::new(AtomicBool::new(false));
        self.stop = Some(stop.clone());
        let tx = ctx.tx.clone();
        std::thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                let summary = std::fs::read_to_string(SUMMARY).ok().and_then(|t| parse(&t));
                tx.send(AppEvent::NeoCyber(Update::Status { winws: running("winws.exe"), summary }));
                std::thread::sleep(Duration::from_secs(3));
            }
        });
        self.testing = true;
        test(ctx.tx.clone());
    }

    fn on_close(&mut self, _ctx: &mut Ctx) {
        if let Some(s) = self.stop.take() {
            s.store(true, Ordering::Relaxed);
        }
    }

    fn draw(&mut self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let small = TextStyle { size: 11.0, color: theme.subtext, ..TextStyle::default() };
        if !self.installed {
            let row = |y: f32| RectF { x: area.x, y: area.y + y, w: area.w, h: LINE_H };
            let centre = TextStyle { align: Align::Center, ..small.clone() };
            p.text(tr("NeoCyber is not installed on this computer."), row(6.0), &TextStyle { color: theme.text, ..centre.clone() });
            p.text(tr("To install it, just click this link:"), row(6.0 + LINE_H + 4.0), &centre);
            let link = row(6.0 + 2.0 * (LINE_H + 4.0));
            p.text("github.com/NightKnight-nx2/neocyber", link, &TextStyle { color: theme.accent, weight: 700, ..centre });
            hits.push(HitRegion { rect: link, action: Action::Neo(NeoAction::Get), drag: false });
            return;
        }
        if !self.seen {
            return p.text(tr("Measuring…"), area, &TextStyle { align: Align::Center, ..small });
        }
        let Some(s) = self.summary.clone() else {
            let note = tr("Run neocyber-panel-kur.bat once to connect NeoCyber.");
            return p.text(note, area, &TextStyle { align: Align::Center, ..small });
        };

        let status = if self.winws {
            tr("On (Zapret)")
        } else if s.dns {
            tr("On (DNS only)")
        } else {
            tr("Off")
        };
        let title = TextStyle { size: 15.0, weight: 700, color: theme.text, ..TextStyle::default() };
        p.text(&status, RectF { h: PILL_H, ..area }, &title);
        let mut right = area.x + area.w;
        pill(p, &mut right, area.y, &tr("Retry"), NeoAction::Retry, hits);
        pill(p, &mut right, area.y, &tr("Turn on"), NeoAction::On, hits);
        pill(p, &mut right, area.y, &tr("Turn off"), NeoAction::Off, hits);
        pill(p, &mut right, area.y, &tr("Test"), NeoAction::Test, hits);

        let mut y = area.y + PILL_H + 6.0;
        let line = |p: &mut Painter, y: f32, text: &str, style: &TextStyle| {
            p.text(text, RectF { x: area.x, y, w: area.w, h: LINE_H }, style);
        };
        let reach = match &self.test {
            _ if self.testing => tr("Testing…").to_string(),
            Some(ok) => HOSTS.iter().zip(ok).map(|((n, _), ok)| format!("{n} {}", if *ok { "✓" } else { "✗" })).collect::<Vec<_>>().join("   "),
            None => String::new(),
        };
        line(p, y, &reach, &TextStyle { color: theme.text, ..small.clone() });
        y += LINE_H;
        let strategy = match s.durum.as_str() {
            "zapret" => s.strateji.clone(),
            "dns" => "DNS".into(),
            "yok" => tr("No working fix").into(),
            _ => "—".into(),
        };
        line(p, y, &format!("{}: {strategy}   ·   {}", tr("Strategy"), s.guncel), &small);
        y += LINE_H + 4.0;

        // The newest lines that fit, without the date.
        let fit = ((area.y + area.h - y) / LINE_H).max(0.0) as usize;
        for l in &s.log[s.log.len().saturating_sub(fit)..] {
            line(p, y, l.get(11..).unwrap_or(l), &small);
            y += LINE_H;
        }
    }

    fn on_action(&mut self, a: &Action, ctx: &mut Ctx) -> bool {
        let Action::Neo(a) = a else { return false };
        match a {
            NeoAction::Off => run("Kapat", false),
            NeoAction::On => run("Ac", false),
            NeoAction::Retry => run("Yeniden", true),
            NeoAction::Get => crate::controls::system::open(REPO),
            NeoAction::Test => {
                if !self.testing {
                    self.testing = true;
                    test(ctx.tx.clone());
                }
            }
        }
        true
    }

    fn on_event(&mut self, e: &AppEvent, _ctx: &mut Ctx) -> bool {
        match e {
            AppEvent::NeoCyber(Update::Status { winws, summary }) => {
                self.winws = *winws;
                self.summary = summary.clone();
                self.seen = true;
                true
            }
            AppEvent::NeoCyber(Update::Test(ok)) => {
                self.test = Some(ok.clone());
                self.testing = false;
                true
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::parse;

    #[test]
    fn a_summary_with_a_byte_order_mark_is_read() {
        let s = parse("\u{feff}{\"durum\":\"zapret\",\"dns\":true,\"log\":[\"a\"]}").unwrap();
        assert_eq!((s.durum.as_str(), s.dns, s.log.len()), ("zapret", true, 1));
    }
}
