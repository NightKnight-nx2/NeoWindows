//! NeoWindows: archives. ZIP (files.rs) and 7z are done here; RAR is left to
//! an installed WinRAR, the only thing allowed to write it.

use std::fs::File;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

use sevenz_rust2::encoder_options::Lzma2Options;
use sevenz_rust2::{ArchiveEntry, ArchiveReader, ArchiveWriter, Password};

use super::files;

/// No archive is unpacked past this much.
const MOST_UNPACKED: u64 = 20 << 30;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Packer {
    Zip,
    SevenZ,
    Rar,
}

impl Packer {
    pub fn ending(self) -> &'static str {
        match self {
            Packer::Zip => "zip",
            Packer::SevenZ => "7z",
            Packer::Rar => "rar",
        }
    }
}

/// How hard to press.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Level {
    Fast,
    Normal,
    Most,
}

fn words(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// WinRAR's command line program, where it is installed.
pub fn winrar() -> Option<PathBuf> {
    ["ProgramW6432", "ProgramFiles", "ProgramFiles(x86)"]
        .iter()
        .filter_map(std::env::var_os)
        .map(|dir| Path::new(&dir).join("WinRAR").join("Rar.exe"))
        .find(|p| p.is_file())
}

fn rar(args: &mut Command) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        args.creation_flags(CREATE_NO_WINDOW);
    }
    let status = args.stdin(std::process::Stdio::null()).status().map_err(words)?;
    match status.code() {
        Some(0) => Ok(()),
        Some(11) => Err("password protected".to_string()),
        code => Err(format!("WinRAR: {}", code.unwrap_or(-1))),
    }
}

fn need_winrar() -> Result<PathBuf, String> {
    winrar().ok_or_else(|| "WinRAR (Rar.exe) not found".to_string())
}

/// The names the inputs go in under, each once.
fn named(inputs: &[PathBuf]) -> Vec<(PathBuf, String)> {
    let mut taken = std::collections::BTreeSet::new();
    let mut out = Vec::new();
    for path in inputs {
        let Some(name) = path.file_name().map(|n| n.to_string_lossy().into_owned()) else { continue };
        let mut as_name = name.clone();
        let mut n = 2;
        while !taken.insert(as_name.to_lowercase()) {
            as_name = format!("{n} - {name}");
            n += 1;
        }
        out.push((path.clone(), as_name));
    }
    out
}

fn sevenz(inputs: &[PathBuf], out: &Path, level: Level) -> Result<(), String> {
    let preset = match level {
        Level::Fast => 1,
        Level::Normal => 5,
        Level::Most => 9,
    };
    let file = File::options().write(true).create_new(true).open(out).map_err(words)?;
    let done = (|| {
        let mut to = ArchiveWriter::new(file).map_err(words)?;
        to.set_content_methods(vec![Lzma2Options::from_level(preset).into()]);
        let mut work = named(inputs);
        while let Some((path, name)) = work.pop() {
            // Links aren't followed.
            let kind = std::fs::symlink_metadata(&path).map_err(words)?.file_type();
            if kind.is_dir() {
                to.push_archive_entry(ArchiveEntry::new_directory(&name), None::<File>).map_err(words)?;
                for entry in std::fs::read_dir(&path).map_err(words)? {
                    let entry = entry.map_err(words)?;
                    work.push((entry.path(), format!("{name}/{}", entry.file_name().to_string_lossy())));
                }
            } else if kind.is_file() && path != out {
                let data = File::open(&path).map_err(words)?;
                to.push_archive_entry(ArchiveEntry::from_path(&path, name), Some(data)).map_err(words)?;
            }
        }
        to.finish().map_err(words)?;
        Ok::<(), String>(())
    })();
    if done.is_err() {
        let _ = std::fs::remove_file(out);
    }
    done
}

/// Packs the files and folders into `out`, which must not be there yet.
pub fn pack(kind: Packer, level: Level, inputs: &[PathBuf], out: &Path) -> Result<(), String> {
    // Given nothing, Rar.exe would pack whatever folder it happens to be in.
    if inputs.is_empty() {
        return Err("nothing to pack".to_string());
    }
    match kind {
        Packer::Zip => files::zip(inputs, out, match level {
            Level::Fast => 1,
            Level::Normal => 6,
            Level::Most => 9,
        }),
        Packer::SevenZ => sevenz(inputs, out, level),
        Packer::Rar => {
            let exe = need_winrar()?;
            if out.exists() {
                return Err("the archive is there already".to_string());
            }
            let press = match level {
                Level::Fast => "-m1",
                Level::Normal => "-m3",
                Level::Most => "-m5",
            };
            let done = rar(Command::new(exe).args(["a", "-r", "-ep1", "-idq", "-y", press, "--"]).arg(out).args(inputs));
            if done.is_err() {
                let _ = std::fs::remove_file(out);
            }
            done
        }
    }
}

/// A name from an archive that stays inside the folder it is unpacked into.
fn inside(name: &str) -> Option<PathBuf> {
    let name = name.replace('\\', "/");
    let mut out = PathBuf::new();
    for part in Path::new(&name).components() {
        match part {
            Component::Normal(p) if !p.to_string_lossy().contains(':') => out.push(p),
            Component::CurDir => {}
            _ => return None,
        }
    }
    (!out.as_os_str().is_empty()).then_some(out)
}

fn un7z(archive: &Path, dir: &Path) -> Result<(), String> {
    let mut from = ArchiveReader::open(archive, Password::empty()).map_err(words)?;
    if from.archive().files.iter().map(ArchiveEntry::size).fold(0u64, u64::saturating_add) > MOST_UNPACKED {
        return Err("the archive is too large".to_string());
    }
    let mut wrong = None;
    from.for_each_entries(|entry, reader| {
        let step = (|| {
            let to = dir.join(inside(entry.name()).ok_or("unsafe path in the archive")?);
            if entry.is_directory() {
                return std::fs::create_dir_all(&to).map_err(words);
            }
            if let Some(parent) = to.parent() {
                std::fs::create_dir_all(parent).map_err(words)?;
            }
            let mut file = File::options().write(true).create_new(true).open(&to).map_err(words)?;
            io::copy(reader, &mut file).map_err(words)?;
            Ok(())
        })();
        Ok(match step {
            Ok(()) => true,
            Err(e) => {
                wrong = Some(e);
                false
            }
        })
    })
    .map_err(words)?;
    wrong.map_or(Ok(()), Err)
}

/// Unpacks into `dir`, which must not be there yet. Nothing lands outside it.
pub fn extract(archive: &Path, dir: &Path) -> Result<(), String> {
    let ending = archive.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if ending == "zip" {
        return files::unzip(archive, dir);
    }
    std::fs::create_dir(dir).map_err(words)?;
    let done = match ending.as_str() {
        "7z" => un7z(archive, dir),
        "rar" => need_winrar().and_then(|exe| {
            // WinRAR takes a target for a folder when it ends in a slash.
            let mut target = dir.as_os_str().to_owned();
            target.push(std::path::MAIN_SEPARATOR_STR);
            // -p-: never stop to ask for a password; -o-: never write over.
            rar(Command::new(exe).args(["x", "-idq", "-o-", "-p-", "--"]).arg(archive).arg(target))
        }),
        _ => Err("not an archive".to_string()),
    };
    if done.is_err() {
        let _ = std::fs::remove_dir_all(dir);
    }
    done
}

/// The same files in another kind of archive.
pub fn repack(archive: &Path, kind: Packer, level: Level, out: &Path) -> Result<(), String> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let work = std::env::temp_dir().join(format!("neowindows-repack-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
    let _ = std::fs::remove_dir_all(&work);
    let done = extract(archive, &work).and_then(|()| {
        let inputs: Vec<PathBuf> = std::fs::read_dir(&work).map_err(words)?.map(|e| e.map(|e| e.path()).map_err(words)).collect::<Result<_, _>>()?;
        pack(kind, level, &inputs, out)
    });
    let _ = std::fs::remove_dir_all(&work);
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn archives_come_back_as_they_went_in() {
        let d = std::env::temp_dir().join(format!("neo-arch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("klasör/iç")).unwrap();
        std::fs::write(d.join("klasör/iç/şğ.txt"), "merhaba ".repeat(100)).unwrap();
        std::fs::write(d.join("tek.txt"), "bir").unwrap();
        std::fs::write(d.join("boş.txt"), "").unwrap();
        let inputs = [d.join("klasör"), d.join("tek.txt"), d.join("boş.txt")];
        for level in [Level::Fast, Level::Normal, Level::Most] {
            let a = d.join(format!("{level:?}.7z"));
            pack(Packer::SevenZ, level, &inputs, &a).unwrap();
            assert!(pack(Packer::SevenZ, level, &inputs, &a).is_err(), "never over a file");
            let out = d.join(format!("out-{level:?}"));
            extract(&a, &out).unwrap();
            assert_eq!(std::fs::read_to_string(out.join("klasör/iç/şğ.txt")).unwrap(), "merhaba ".repeat(100));
            assert_eq!(std::fs::read_to_string(out.join("tek.txt")).unwrap(), "bir");
            assert!(out.join("boş.txt").exists());
        }
        repack(&d.join("Fast.7z"), Packer::Zip, Level::Most, &d.join("again.zip")).unwrap();
        extract(&d.join("again.zip"), &d.join("out-zip")).unwrap();
        assert_eq!(std::fs::read_to_string(d.join("out-zip/tek.txt")).unwrap(), "bir");
        assert_eq!(inside("a/../../b"), None);
        assert_eq!(inside("C:/x"), None);
        assert_eq!(inside("/etc/x"), None);
        let _ = std::fs::remove_dir_all(d);
    }
}
