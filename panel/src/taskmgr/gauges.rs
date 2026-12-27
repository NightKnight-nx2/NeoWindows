//! NeoWindows: processor, memory, the chosen graphics card, temperature,
//! battery, disk and network. Measures only while the tab is open.

use std::collections::HashMap;

use super::panel::{C_DISK, C_GPU, C_HOT, C_MEM, C_NET, History, RATE_FLOOR, TaskAction, Tile, draw_tile, faint, fmt_rate};
use super::sampler::{GpuReading, Sampler, SystemSample};
use crate::config::SortBy;
use crate::events::AppEvent;
use crate::i18n::tr;
use crate::layout::RectF;
use crate::panels::{Ctx, Panel, PanelId};
use crate::profiles::Profile;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::{Align, Painter, TextStyle};

const GAP: f32 = 6.0;
const PILL_H: f32 = 22.0;
const TILE_MAX_H: f32 = 80.0;

#[derive(Default)]
pub struct GaugePanel {
    sampler: Option<Sampler>,
    sample: Option<SystemSample>,
    battery: Option<(u8, bool)>,
    /// The picked card's name, kept in data\gpu.txt.
    picked: Option<String>,
    cpu: History,
    mem: History,
    disk: History,
    net: History,
    /// Per card, so the graph is there when switching to it.
    gpu: HashMap<String, (History, History)>,
    charge: History,
}

/// "NVIDIA GeForce RTX 4050 Laptop GPU" is "RTX 4050".
fn short_name(name: &str) -> String {
    let mut s = name.replace("(R)", "").replace("(TM)", "");
    for part in ["NVIDIA ", "GeForce ", "Intel ", "AMD ", "Radeon ", " Laptop GPU", " Graphics"] {
        s = s.replace(part, "");
    }
    let s = s.trim();
    if s.is_empty() { name.to_string() } else { s.to_string() }
}

fn picked_file() -> std::path::PathBuf {
    crate::config::data_dir().join("gpu.txt")
}

impl GaugePanel {
    /// The picked card; without a pick, the NVIDIA one, else the first.
    fn shown<'a>(&self, s: &'a SystemSample) -> Option<&'a GpuReading> {
        let picked = self.picked.as_deref();
        s.gpus
            .iter()
            .find(|g| Some(g.name.as_str()) == picked)
            .or_else(|| s.gpus.iter().find(|g| g.name.contains("NVIDIA")))
            .or_else(|| s.gpus.first())
    }

    fn take(&mut self, s: &SystemSample) {
        if s.reading {
            self.cpu.push(s.cpu);
            self.mem.push(if s.mem_total > 0 { s.mem_used as f32 * 100.0 / s.mem_total as f32 } else { 0.0 });
            self.disk.push(s.disk_bps as f32);
            self.net.push(s.net_bps as f32);
            for g in &s.gpus {
                let (usage, temp) = self.gpu.entry(g.name.clone()).or_default();
                usage.push(g.usage.unwrap_or(0.0));
                temp.push(g.temp_c.unwrap_or(0) as f32);
            }
            self.battery = crate::controls::system::battery();
            self.charge.push(self.battery.map_or(0.0, |(p, _)| p as f32));
        }
        self.sample = Some(s.clone());
    }
}

fn row(p: &mut Painter, area: RectF, y: f32, h: f32, tiles: &[Tile]) {
    let w = (area.w - GAP * (tiles.len() - 1) as f32) / tiles.len() as f32;
    for (i, t) in tiles.iter().enumerate() {
        draw_tile(p, RectF { x: area.x + i as f32 * (w + GAP), y, w, h }, t);
    }
}

impl Panel for GaugePanel {
    fn id(&self) -> PanelId {
        PanelId::Gauges
    }

    fn on_open(&mut self, ctx: &mut Ctx) {
        if self.picked.is_none() {
            self.picked = std::fs::read_to_string(picked_file()).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        }
        if self.sampler.is_none() {
            self.sampler = Some(Sampler::start(ctx.tx.clone(), 0, SortBy::default()));
        }
    }

    fn on_close(&mut self, _ctx: &mut Ctx) {
        if let Some(s) = self.sampler.take() {
            s.stop();
        }
    }

    fn draw(&mut self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let Some(s) = self.sample.as_ref() else {
            let st = TextStyle { size: 13.0, color: theme.subtext, align: Align::Center, ..TextStyle::default() };
            p.text(tr("Measuring…"), area, &st);
            return;
        };
        let gpu = self.shown(s);

        // Which card.
        let mut x = area.x;
        for (i, g) in s.gpus.iter().enumerate().take(4) {
            let name = short_name(&g.name);
            let measure = TextStyle { size: 11.0, weight: 600, ..TextStyle::default() };
            let w = p.text_width(&name, &measure).ceil() + 22.0;
            let pill = RectF { x, y: area.y, w, h: PILL_H };
            let on = gpu.is_some_and(|c| c.name == g.name);
            p.round_rect(pill, PILL_H / 2.0, faint(if on { theme.accent } else { theme.text }, if on { 0x33 } else { 0x12 }));
            let color = if on { theme.accent } else { theme.subtext };
            p.text(&name, pill, &TextStyle { color, align: Align::Center, ..measure });
            hits.push(HitRegion { rect: pill, action: Action::Task(TaskAction::PickGpu(i as u8)), drag: false });
            x += w + GAP;
        }

        // Power profile, on the right of the same row.
        let now = crate::profiles::current();
        let mut right = area.x + area.w;
        for (i, profile) in crate::profiles::ALL.into_iter().enumerate().rev() {
            let name = tr(match profile {
                Profile::Performance => "Performance",
                Profile::Balanced => "Balanced",
                Profile::Saver => "Saver",
            });
            let measure = TextStyle { size: 11.0, weight: 600, ..TextStyle::default() };
            let w = p.text_width(&name, &measure).ceil() + 22.0;
            let pill = RectF { x: right - w, y: area.y, w, h: PILL_H };
            let on = profile == now;
            p.round_rect(pill, PILL_H / 2.0, faint(if on { theme.accent } else { theme.text }, if on { 0x33 } else { 0x12 }));
            let color = if on { theme.accent } else { theme.subtext };
            p.text(&name, pill, &TextStyle { color, align: Align::Center, ..measure });
            hits.push(HitRegion { rect: pill, action: Action::Task(TaskAction::PickProfile(i as u8)), drag: false });
            right -= w + GAP;
        }

        let h = ((area.h - PILL_H - 2.0 * GAP) / 2.0).min(TILE_MAX_H);
        let y1 = area.y + PILL_H + GAP;
        let mem_pct = if s.mem_total > 0 { s.mem_used * 100 / s.mem_total } else { 0 };
        let history = gpu.and_then(|g| self.gpu.get(&g.name));
        let usage = gpu.and_then(|g| g.usage).map_or("—".into(), |u| format!("{u:.0}%"));
        let temp = gpu.and_then(|g| g.temp_c).map_or("—".into(), |t| format!("{t}°C"));
        let battery = self.battery.map_or("—".into(), |(pct, charging)| if charging { format!("{pct}% ⚡") } else { format!("{pct}%") });
        row(p, area, y1, h, &[
            Tile { label: tr("CPU"), value: format!("{:.0}%", s.cpu), points: self.cpu.points(100.0), color: theme.accent },
            Tile { label: tr("RAM"), value: format!("{mem_pct}%"), points: self.mem.points(100.0), color: C_MEM },
            Tile { label: tr("GPU"), value: usage, points: history.map_or_else(Vec::new, |h| h.0.points(100.0)), color: C_GPU },
        ]);
        row(p, area, y1 + h + GAP, h, &[
            Tile { label: tr("TEMP"), value: temp, points: history.map_or_else(Vec::new, |h| h.1.points(100.0)), color: C_HOT },
            Tile { label: tr("BATTERY"), value: battery, points: self.charge.points(100.0), color: C_GPU },
            Tile { label: tr("DISK"), value: fmt_rate(s.disk_bps), points: self.disk.points(RATE_FLOOR), color: C_DISK },
            Tile { label: tr("NET"), value: fmt_rate(s.net_bps), points: self.net.points(RATE_FLOOR), color: C_NET },
        ]);
    }

    fn on_action(&mut self, a: &Action, _ctx: &mut Ctx) -> bool {
        if let Action::Task(TaskAction::PickProfile(i)) = a {
            let Some(p) = crate::profiles::ALL.get(*i as usize) else { return false };
            crate::profiles::choose(*p);
            return true;
        }
        let Action::Task(TaskAction::PickGpu(i)) = a else { return false };
        let Some(g) = self.sample.as_ref().and_then(|s| s.gpus.get(*i as usize)) else { return false };
        self.picked = Some(g.name.clone());
        let _ = std::fs::write(picked_file(), &g.name);
        true
    }

    fn on_event(&mut self, e: &AppEvent, _ctx: &mut Ctx) -> bool {
        match e {
            AppEvent::TaskSample(s) if self.sampler.is_some() => {
                self.take(s);
                true
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::short_name;

    #[test]
    fn a_card_is_called_by_its_model() {
        assert_eq!(short_name("NVIDIA GeForce RTX 4050 Laptop GPU"), "RTX 4050");
        assert_eq!(short_name("Intel(R) Iris(R) Xe Graphics"), "Iris Xe");
    }
}
