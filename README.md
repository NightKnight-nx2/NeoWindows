# NeoWindows

**English** · [Türkçe](README.tr.md)

A panel and a set of setup scripts that make Windows 11 quieter, quicker to use and easier to read. The panel is a fork of [PixelPerch](https://github.com/Rover1218/PixelPerch) (MIT): an island at the top of the screen and an optional dock that replaces the taskbar.

## Screenshots

<table>
<tr><td align="center"><img src="docs/ring.png" width="260" alt="Ctrl + drag: ring"><br>Ctrl + drag: ring</td><td align="center"><img src="docs/ring-more.png" width="260" alt="Mouse wheel: second ring"><br>Mouse wheel: second ring</td><td align="center"><img src="docs/ring-pdf.png" width="260" alt="PDF actions"><br>PDF actions</td></tr>
</table>

<p align="center"><img src="docs/drop.png" width="500" alt="Drop a file on the island: shelf, convert, or see who is locking it"><br>Drop a file on the island: shelf, convert, or see who is locking it</p>

<table>
<tr><td align="center"><img src="docs/media.png" width="400" alt="Island: media"><br>Island: media</td><td align="center"><img src="docs/gauges.png" width="400" alt="Gauges"><br>Gauges</td></tr>
<tr><td align="center"><img src="docs/health.png" width="400" alt="Health"><br>Health</td><td align="center"><img src="docs/tools.png" width="400" alt="Screenshot and convert"><br>Screenshot and convert</td></tr>
<tr><td align="center"><img src="docs/calendar.png" width="400" alt="Calendar"><br>Calendar</td><td align="center"><img src="docs/processes.png" width="400" alt="Processes"><br>Processes</td></tr>
</table>

<p align="center"><img src="docs/dock.png" width="600" alt="Dock"><br>Dock</p>

## What NeoWindows adds to PixelPerch

- **Gauges** tab: CPU, RAM, GPU (selectable), temperature, disk, network
- **Health** tab: battery wear, SSD health log, memory test record
- **Power profiles**: Performance while charging, Saver on battery, or picked by hand (`data\profiles.toml`)
- **Ctrl + drag a file**: a ring of actions. Convert images (including WEBP, GIF, ICO, HEIC), join, split and compress PDFs, make and open ZIP / 7z / RAR, compress video and audio
- **Who is locking this file?** from the island and the right-click menu
- **File search** through [Everything](https://www.voidtools.com) (Alt+Space), with Windows' right-click menu on results
- **Notifications** on the island, with WhatsApp "open chat" and "reply"
- **NeoCyber** tab for [NeoCyber](https://github.com/NightKnight-nx2/neocyber) (Zapret)

## Requirements

- Windows 11, x64. Only tried on one laptop (Intel + NVIDIA).
- An account that is an administrator
- `winget`, if the setup is to install Everything
- Optional: WinRAR (to create RAR), Windows' HEIF extensions (for HEIC)

## Install

### From a release

1. Download `NeoWindows-win-x64.zip` from **Releases**.
2. Right-click the zip → Properties → **Unblock**, then extract it.
3. Run `kur.bat`.

The program is not code-signed, so Windows SmartScreen may warn about it. Compare the SHA-256 on the release page, or build it yourself.

### From source

Needs Visual Studio with "Desktop development with C++" and [Rust](https://rustup.rs). Run `derle.bat`, then `kur.bat`.

## What the setup does

Every step asks first. Enter means **no**. What changes is recorded so it can be undone.

| Step | What happens |
|---|---|
| Restore point | Optional, before anything else |
| Panel | Copied to `%LOCALAPPDATA%\Programs\NeoWindows` |
| Dock, theme | Your choice. Your wallpaper is never touched |
| Start at sign-in | A scheduled task with normal rights |
| Everything | Installed if missing, then set to start quietly with no tray icon and no update prompt |
| Panel tray icon | Can be hidden; right-click the island for Settings and Quit |
| Startup programs | Goes through them one by one; they are switched off like in Task Manager, not deleted |
| Windows banners | Off, so notifications come from the island |
| Bing in Start, Windows Search | Each can be turned off |
| Right-click menu | "Who is locking it?" |
| NeoCyber | See below |

## Search switches on their own

In `araclar\`, without running the whole setup:

| File | Does |
|---|---|
| `windows-arama-kapat.bat` / `windows-arama-ac.bat` | Turns Windows Search (indexing) off / on |
| `bing-arama-kapat.bat` / `bing-arama-ac.bat` | Turns web results in Start search off / on |

## With and without NeoCyber

NeoCyber is a separate project and is **not** included or installed.

### If NeoCyber is already installed

`kur.bat` finds `C:\ProgramData\NeoCyber` and offers to connect it. That adds two scripts in `C:\Program Files\NeoWindows` and a task that runs as SYSTEM every 5 minutes and writes a status summary (no network name, no MAC address). The tab can then show the status and turn NeoCyber on or off; Windows asks for consent each time. NeoCyber's own files are not changed.

### If it is not installed

The NeoCyber tab says so and shows a link to the repository. After installing it from there, run `kur.bat` again.

## Later

- **`bakim.bat`**: programs like to add themselves back to startup, often after an update. This switches off again what you switched off before, asks about new ones, and can reapply the Everything settings.
- **`kaldir.bat`**: undoes what the setup recorded. Everything and NeoCyber stay installed.

## Good to know

- Do not run it next to PixelPerch: they share one identity and only one can run.
- Automatic updates are off, because PixelPerch's releases would replace this build. Get new versions from this repository.
- For notifications, Windows needs the app to have a package identity. The panel asks for administrator rights once to trust the certificate of PixelPerch's small package (`CN=PixelPerch Dev`, in the machine's *Trusted People* store). `kaldir.bat` can remove it.
- Power profiles change screen brightness and refresh rate on their own. Set `auto = false` in `data\profiles.toml` to stop that.
- Your settings and history stay in `data` beside the program. Online features are PixelPerch's (see [panel/PRIVACY.md](panel/PRIVACY.md)); the NeoCyber tab also tests Discord, YouTube and Steam while open.
- The text added by NeoWindows is in English and Turkish.

## Layout

```
panel/    source of the panel (Rust)
araclar/  search switches
setup/    setup, upkeep, removal, build and packaging scripts
*.bat     what you run
```

## Changing it with an AI assistant

[AGENTS.md](AGENTS.md) tells a coding assistant where each setting lives and what it must not touch. Give it the repository and say what you want.

## Making a release

1. `derle.bat`
2. `paketle.bat` makes `dist\NeoWindows-win-x64.zip` and prints its SHA-256.
3. Upload both to a new GitHub release.

## Credits and licence

MIT, see [LICENSE](LICENSE). The panel is built on [PixelPerch](https://github.com/Rover1218/PixelPerch) by Rover1218. The Ctrl-drag ring is inspired by the radial menu of [Filee](https://github.com/KnifeLemon/Filee) by KnifeLemon; it was written anew for this panel. File search uses [Everything](https://www.voidtools.com) by voidtools, installed separately.
