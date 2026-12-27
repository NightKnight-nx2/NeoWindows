# Instructions for AI assistants

You are helping someone adjust **their own** NeoWindows setup: looks, performance, power. Read this before changing anything.

## Rules

1. **Look first.** Read the current file or system value before proposing a change.
2. **Ask before each change**, say what it does, what it costs and how to undo it. Do not apply a batch of "optimisations" at once.
3. **Back up** a file before editing it. Keep every system change reversible; add it to `setup/kaldir.ps1` if you add it to `setup/kur.ps1`.
4. **Never** disable or weaken Windows security (Defender, firewall, UAC, updates, SmartScreen), delete user files, or uninstall programs unless the user asks for exactly that.
5. **NeoCyber** is a separate network tool. Do not touch its files, tasks or processes (`NeoCyber-Ajan`, `winws.exe`, `C:\ProgramData\NeoCyber`) unless asked.
6. **Measure** before and after a performance change. If you cannot show a gain, say so.
7. Do not copy the user's settings, names or paths into the repository.

## Where to change what

| Goal | File |
|---|---|
| Colours, island, dock, tabs, notifications | `%LOCALAPPDATA%\Programs\NeoWindows\data\config.toml` |
| Power profiles | `...\data\profiles.toml` |
| Which system changes the setup offers | `setup/kur.ps1` (undo: `setup/kaldir.ps1`) |
| Startup programs, Everything settings | `setup/ortak.ps1`, run through `bakim.bat` |
| Windows Search, Bing in Start | the files in `araclar/` |
| Anything the settings cannot do | `panel/src` (then rebuild) |

A panel built from source and not installed keeps `data` beside its `.exe`.

## config.toml

The panel reloads it when saved. **Unknown keys are rejected** and the old settings stay, so only use keys that exist in `panel/src/config/mod.rs`. Missing keys take defaults. `theme`, `panels` and `panels_version` must stand above the first `[table]`.

```toml
theme = "mytheme"   # built in: glass, mono, black, graphite, light, ocean, forest, sunset, rose, violet
panels = ["music", "gauges", "health", "neocyber", "search", "calendar", "tools", "shelf", "taskmgr", "clipboard", "notifications", "controls"]
panels_version = 5  # tabs: the above, plus ai, todo, notes, widgets, wallpapers, screentime

[themes.mytheme]
backdrop = "glass"      # or "solid"
tint = "#0E111AE1"      # #RRGGBB or #RRGGBBAA
text = "#F0E4C8"
subtext = "#F0E4C899"
accent = "#D4A74A"

[general]
language = "system"     # or en, tr, ...
updates = false         # leave off

[island]
shape = "hanging"       # or "floating"
open_on = "hover"       # or "click"
idle = "clock"          # line, pill, hidden
hide_in_fullscreen = true

[taskbar]
enabled = true          # the dock replaces the taskbar
autohide = true
height = 48.0           # 32 to 72
icons = 100.0           # 100 to 150
zoom = true
temperature = true      # graphics card temperature

[notifications]
enabled = true
without_banners = false
```

## profiles.toml

`auto = true` switches to `[performance]` on the charger and `[saver]` on battery. Each of `[performance]`, `[balanced]`, `[saver]` has `brightness` (percent), `refresh` (Hz, 0 = highest) and `close` (program names to close; `"!name.exe"` forces it, which loses unsaved work, so ask first).

## Performance ideas worth checking

Startup entries, programs that idle with much memory, vendor helper services, Windows Search versus Everything. What helps depends on the machine: check what is really running, and do not switch off a driver or vendor service you cannot identify.

## Building and checking

`derle.bat` (or `cargo build --release` in `panel/`), `cargo test` in `panel/`. Close the running panel before building. Scripts in `setup/` are Windows PowerShell 5.1: keep them ASCII with CRLF line ends.
