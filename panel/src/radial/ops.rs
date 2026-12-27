//! NeoWindows: what each slice of the radial menu is and does.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use super::archive::{self, Level, Packer};
use super::files;
use crate::i18n::{tr, trf};
use crate::render::picture;
use crate::tools::convert::{self, Kind, To, ending_of};
use crate::tools::{documents, media};

/// What a smaller picture or PDF is to be like.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Small {
    /// JPEG at this quality, in percent.
    Quality(u8),
    Half,
    /// No bigger than this many kilobytes.
    Under(u32),
    Lossless,
    /// Photographs in a PDF redone, a little or a lot.
    Photos(bool),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Item {
    Make(To),
    Webp,
    Heic,
    Gif,
    Ico,
    /// Opens the second ring: how hard to press.
    Archive(Packer),
    Press(Packer, Level),
    Unzip,
    Join,
    Split,
    /// Opens the second ring: how much smaller.
    Less,
    Small(Small),
    /// A film (false) or a sound (true), smaller.
    Media(media::Less, bool),
}

impl Item {
    pub fn label(self) -> &'static str {
        match self {
            Item::Make(to) => to.label(),
            Item::Webp => "WEBP",
            Item::Heic => "HEIC",
            Item::Gif => "GIF",
            Item::Ico => "ICO",
            Item::Archive(Packer::Zip) => "ZIP",
            Item::Archive(Packer::SevenZ) => "7Z",
            Item::Archive(Packer::Rar) => "RAR",
            Item::Press(_, Level::Fast) => tr("Fast"),
            Item::Press(_, Level::Normal) => tr("Normal"),
            Item::Press(_, Level::Most) => tr("Smallest"),
            Item::Unzip => tr("Extract"),
            Item::Join => tr("Join"),
            Item::Split => tr("Split"),
            Item::Less => tr("Compress"),
            Item::Small(Small::Quality(q)) if q >= 80 => tr("Quality 85"),
            Item::Small(Small::Quality(_)) => tr("Quality 60"),
            Item::Small(Small::Half) => tr("Half size"),
            Item::Small(Small::Under(kb)) if kb >= 1024 => "≤ 1 MB",
            Item::Small(Small::Under(_)) => "≤ 300 KB",
            Item::Small(Small::Lossless) => tr("Lossless"),
            Item::Small(Small::Photos(false)) => tr("Medium"),
            Item::Small(Small::Photos(true)) => tr("Smallest"),
            Item::Media(media::Less::Tier(0), false) => tr("Same size"),
            Item::Media(media::Less::Tier(1), false) => "720p",
            Item::Media(media::Less::Tier(_), false) => "480p",
            Item::Media(media::Less::Tier(0), true) => "192 kbit",
            Item::Media(media::Less::Tier(1), true) => "128 kbit",
            Item::Media(media::Less::Tier(_), true) => "96 kbit",
            Item::Media(media::Less::Under(mb), _) if mb >= 25 => "≤ 25 MB",
            Item::Media(media::Less::Under(_), _) => "≤ 10 MB",
        }
    }

    pub fn glyph(self) -> char {
        match self {
            Item::Make(To::Pdf) => '\u{EA90}',
            Item::Make(To::Mp4 | To::Mp4Small) => '\u{E714}',
            Item::Make(To::Mp3 | To::M4a | To::Wav | To::Flac) => '\u{E8D6}',
            Item::Make(To::Png | To::Jpg | To::Bmp | To::Tiff) | Item::Webp | Item::Heic | Item::Gif | Item::Ico => '\u{E91B}',
            Item::Make(_) => '\u{E8A5}',
            Item::Less | Item::Small(_) | Item::Media(..) => '\u{E73F}',
            Item::Archive(_) | Item::Press(..) => '\u{F012}',
            Item::Unzip => '\u{E8B7}',
            Item::Join => '\u{E8F4}',
            Item::Split => '\u{E8C6}',
        }
    }

    /// The second ring this slice opens, if it does.
    pub fn choices(self, paths: &[String]) -> Option<Vec<Item>> {
        match self {
            Item::Archive(kind) => Some([Level::Fast, Level::Normal, Level::Most].map(|l| Item::Press(kind, l)).to_vec()),
            Item::Less => {
                let kind = convert::together(paths)?.0;
                Some(match kind {
                    Kind::Picture => [Small::Quality(85), Small::Quality(60), Small::Half, Small::Under(1024), Small::Under(300)].map(Item::Small).to_vec(),
                    Kind::Pdf => [Small::Lossless, Small::Photos(false), Small::Photos(true)].map(Item::Small).to_vec(),
                    _ => {
                        let sound = kind == Kind::Sound;
                        use media::Less::{Tier, Under};
                        [Tier(0), Tier(1), Tier(2), Under(25), Under(10)].map(|l| Item::Media(l, sound)).to_vec()
                    }
                })
            }
            _ => None,
        }
    }
}

fn is_archive(path: &str) -> bool {
    matches!(ending_of(path).as_str(), "zip" | "7z" | "rar") && !Path::new(path).is_dir()
}

/// The archive slices: not the kind they all are already, and RAR only where
/// WinRAR can write it.
fn packers(paths: &[String]) -> impl Iterator<Item = Item> + '_ {
    [Packer::Zip, Packer::SevenZ, Packer::Rar]
        .into_iter()
        .filter(|&k| k != Packer::Rar || archive::winrar().is_some())
        .filter(|k| !paths.iter().all(|p| is_archive(p) && ending_of(p) == k.ending()))
        .map(Item::Archive)
}

/// The slices for what is dragged, the likeliest first.
pub fn items(paths: &[String]) -> Vec<Item> {
    if paths.is_empty() {
        return Vec::new();
    }
    if paths.iter().all(|p| is_archive(p)) {
        return std::iter::once(Item::Unzip).chain(packers(paths)).collect();
    }
    let Some((kind, same)) = convert::together(paths) else { return packers(paths).collect() };
    let offered = convert::offers(kind, &same, documents::engine(kind));
    let all = |endings: &[&str]| same.iter().all(|f| endings.contains(&ending_of(f).as_str()));
    let mut packed: Vec<Item> = packers(paths).collect();
    let mut out: Vec<Item> = Vec::new();
    match kind {
        Kind::Picture => {
            let first = [To::Png, To::Jpg, To::Pdf];
            out.extend(offered.iter().filter(|t| first.contains(t)).map(|&t| Item::Make(t)));
            if !all(&["heic", "heif"]) {
                out.push(Item::Heic);
            }
            out.push(Item::Less);
            out.push(packed.remove(0));
            if !all(&["webp"]) {
                out.push(Item::Webp);
            }
            out.append(&mut packed);
            out.extend(offered.iter().filter(|t| !first.contains(t)).map(|&t| Item::Make(t)));
            if !all(&["gif"]) {
                out.push(Item::Gif);
            }
            if !all(&["ico"]) {
                out.push(Item::Ico);
            }
        }
        Kind::Pdf => {
            out.push(if same.len() > 1 { Item::Join } else { Item::Split });
            out.push(Item::Less);
            out.extend(offered.into_iter().map(Item::Make));
            out.append(&mut packed);
        }
        _ => {
            out.extend(offered.into_iter().map(Item::Make));
            if matches!(kind, Kind::Video | Kind::Sound) {
                out.push(Item::Less);
            }
            out.append(&mut packed);
        }
    }
    out
}

fn words(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn folder_of(path: &str) -> &Path {
    Path::new(path).parent().unwrap_or(Path::new("."))
}

fn stem_of(path: &str) -> String {
    Path::new(path).file_stem().map_or_else(|| "file".into(), |s| s.to_string_lossy().into_owned())
}

fn save(beside: &str, stem: &str, ending: &str, bytes: &[u8]) -> Result<String, String> {
    let made = convert::write_new(folder_of(beside), stem, ending, bytes).map_err(words)?;
    Ok(made.to_string_lossy().into_owned())
}

/// Premultiplied BGRA to plain RGBA.
fn rgba(px: &[u8]) -> Vec<u8> {
    px.chunks_exact(4)
        .flat_map(|p| {
            let a = u32::from(p[3]);
            let plain = |c: u8| if a == 0 { 0 } else { (u32::from(c) * 255 / a).min(255) as u8 };
            [plain(p[2]), plain(p[1]), plain(p[0]), p[3]]
        })
        .collect()
}

/// Half as wide and high, each pixel the mean of those it stands for.
fn halved(w: u32, h: u32, px: &[u8]) -> (u32, u32, Vec<u8>) {
    let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
    let mut out = Vec::with_capacity(nw as usize * nh as usize * 4);
    for y in 0..nh {
        for x in 0..nw {
            for c in 0..4 {
                let at = |dx: u32, dy: u32| {
                    let (x, y) = ((x * 2 + dx).min(w - 1), (y * 2 + dy).min(h - 1));
                    u32::from(px[(y * w + x) as usize * 4 + c])
                };
                out.push(((at(0, 0) + at(1, 0) + at(0, 1) + at(1, 1) + 2) / 4) as u8);
            }
        }
    }
    (nw, nh, out)
}

const NOT_SMALLER: &str = k!("It can't be made any smaller");
const NO_HEIC: &str = k!("Windows needs the HEIF and HEVC extensions for HEIC");

/// Half as wide and high until a JPEG fits in `most` bytes, trying lower
/// qualities first.
fn under(wic: &picture::Wic, mut w: u32, mut h: u32, mut px: Vec<u8>, most: usize) -> Result<Vec<u8>, String> {
    loop {
        for quality in [0.85, 0.7, 0.55, 0.4] {
            let out = picture::encode_at(wic, w, h, &px, picture::Format::Jpeg, quality).map_err(words)?;
            if out.len() <= most {
                return Ok(out);
            }
        }
        if w.max(h) <= 64 {
            return Err(tr(NOT_SMALLER).to_string());
        }
        (w, h, px) = halved(w, h, &px);
    }
}

fn picture_one(item: Item, file: &str) -> Result<String, String> {
    let wic = picture::factory().map_err(words)?;
    let was = std::fs::metadata(file).map_err(words)?.len();
    let (w, h, px) = convert::read(&wic, file)?;
    let small = format!("{} ({})", stem_of(file), tr("small"));
    match item {
        Item::Webp => save(file, &stem_of(file), "webp", &files::webp(w, h, &rgba(&px))?),
        Item::Heic => {
            let heic = picture::encode(&wic, w, h, &px, picture::Format::Heic).map_err(|e| {
                crate::log::debug(&format!("heic: {e}"));
                tr(NO_HEIC).to_string()
            })?;
            save(file, &stem_of(file), "heic", &heic)
        }
        Item::Gif => save(file, &stem_of(file), "gif", &files::gif(w, h, rgba(&px))?),
        Item::Ico => {
            let (mut w, mut h, mut px) = (w, h, px);
            while w.max(h) > 256 {
                (w, h, px) = halved(w, h, &px);
            }
            let png = picture::encode(&wic, w, h, &px, picture::Format::Png).map_err(words)?;
            save(file, &stem_of(file), "ico", &files::ico(w, h, &png))
        }
        Item::Small(Small::Quality(q)) => {
            let out = picture::encode_at(&wic, w, h, &px, picture::Format::Jpeg, f32::from(q) / 100.0).map_err(words)?;
            if out.len() as u64 >= was {
                return Err(tr(NOT_SMALLER).to_string());
            }
            save(file, &small, "jpg", &out)
        }
        Item::Small(Small::Under(kb)) => {
            let most = kb as usize * 1024;
            if was <= most as u64 {
                return Err(tr("It is already smaller than that").to_string());
            }
            save(file, &small, "jpg", &under(&wic, w, h, px, most)?)
        }
        _ => {
            let (w, h, px) = halved(w, h, &px);
            let (format, ending) = if ending_of(file) == "png" { (picture::Format::Png, "png") } else { (picture::Format::Jpeg, "jpg") };
            let out = picture::encode(&wic, w, h, &px, format).map_err(words)?;
            save(file, &small, ending, &out)
        }
    }
}

fn pdf_one(how: Small, file: &str) -> Result<String, String> {
    let made = match how {
        Small::Photos(hard) => {
            let wic = picture::factory().map_err(words)?;
            let (most, quality) = if hard { (1200, 0.45) } else { (2000, 0.65) };
            files::squeeze(Path::new(file), |jpeg| {
                let source = picture::from_bytes(&wic, jpeg).ok()?;
                let (w, h, px) = picture::pixels(&wic, &source, most).ok()?;
                Some((picture::encode_at(&wic, w, h, &px, picture::Format::Jpeg, quality).ok()?, w, h))
            })?
        }
        _ => files::compress(Path::new(file))?,
    };
    let out = made.ok_or_else(|| tr(NOT_SMALLER).to_string())?;
    save(file, &format!("{} ({})", stem_of(file), tr("small")), "pdf", &out)
}

fn media_one(how: media::Less, sound: bool, file: &str) -> Result<String, String> {
    let ending = if sound { "mp3" } else { "mp4" };
    let was = std::fs::metadata(file).map_err(words)?.len();
    if let media::Less::Under(mb) = how {
        if was <= u64::from(mb) << 20 {
            return Err(tr("It is already smaller than that").to_string());
        }
    }
    let out = convert::write_new(folder_of(file), &format!("{} ({})", stem_of(file), tr("small")), ending, &[]).map_err(words)?;
    let done = media::shrink(Path::new(file), &out, how, sound).and_then(|()| {
        let now = std::fs::metadata(&out).map_err(words)?.len();
        if now >= was { Err(tr(NOT_SMALLER).to_string()) } else { Ok(()) }
    });
    if done.is_err() {
        let _ = std::fs::remove_file(&out);
    }
    done.map(|()| out.to_string_lossy().into_owned())
}

/// A path in `dir` that isn't taken: "name", "name (2)", …
fn free(dir: &Path, stem: &str, ending: &str) -> PathBuf {
    let with = |s: String| dir.join(if ending.is_empty() { s } else { format!("{s}.{ending}") });
    let first = with(stem.to_string());
    if !first.exists() {
        return first;
    }
    (2..).map(|n| with(format!("{stem} ({n})"))).find(|p| !p.exists()).unwrap_or(first)
}

/// Does it: the files made, or why none was.
pub fn run(item: Item, paths: &[String]) -> Result<Vec<String>, String> {
    let first = paths.first().ok_or("no file")?;
    let text = |p: &Path| p.to_string_lossy().into_owned();
    let same = convert::together(paths);
    match item {
        Item::Make(to) => {
            let (kind, same) = same.ok_or("no file")?;
            let done = convert::convert(&same, kind, to, &AtomicBool::new(false), &|_| {});
            if done.made.is_empty() { Err(done.why) } else { Ok(done.made) }
        }
        Item::Webp | Item::Heic | Item::Gif | Item::Ico => {
            let (_, same) = same.ok_or("no file")?;
            same.iter().map(|f| picture_one(item, f)).collect()
        }
        Item::Small(how) => {
            let (kind, same) = same.ok_or("no file")?;
            same.iter().map(|f| if kind == Kind::Pdf { pdf_one(how, f) } else { picture_one(item, f) }).collect()
        }
        Item::Media(how, sound) => {
            let (_, same) = same.ok_or("no file")?;
            same.iter().map(|f| media_one(how, sound, f)).collect()
        }
        // These only open the second ring.
        Item::Archive(_) | Item::Less => Err("no choice made".to_string()),
        Item::Press(kind, level) => {
            if paths.iter().all(|p| is_archive(p)) {
                return paths
                    .iter()
                    .map(|p| {
                        let out = free(folder_of(p), &stem_of(p), kind.ending());
                        archive::repack(Path::new(p), kind, level, &out)?;
                        Ok(text(&out))
                    })
                    .collect();
            }
            let stem = match paths {
                [one] => stem_of(one),
                _ => folder_of(first).file_name().map_or_else(|| "files".into(), |n| n.to_string_lossy().into_owned()),
            };
            let out = free(folder_of(first), &stem, kind.ending());
            archive::pack(kind, level, &paths.iter().map(PathBuf::from).collect::<Vec<_>>(), &out)?;
            Ok(vec![text(&out)])
        }
        Item::Unzip => paths
            .iter()
            .map(|p| {
                let out = free(folder_of(p), &stem_of(p), "");
                archive::extract(Path::new(p), &out)?;
                Ok(text(&out))
            })
            .collect(),
        Item::Join => {
            let (_, mut same) = same.ok_or("no file")?;
            // As a folder lists them.
            same.sort_by_key(|f| f.to_lowercase());
            let joined = files::merge(&same.iter().map(PathBuf::from).collect::<Vec<_>>())?;
            Ok(vec![save(&same[0], &format!("{} ({})", stem_of(&same[0]), tr("joined")), "pdf", &joined)?])
        }
        Item::Split => {
            let mut made = Vec::new();
            files::split(Path::new(first), |n, page| {
                made.push(save(first, &format!("{} - {n}", stem_of(first)), "pdf", page)?);
                Ok(())
            })?;
            Ok(made)
        }
    }
}

/// What the popup says about it.
pub fn told(done: &Result<Vec<String>, String>) -> (bool, String) {
    match done {
        Ok(made) => match made.as_slice() {
            [one] => (true, trf("Saved as {}", &[&Path::new(one).file_name().unwrap_or_default().to_string_lossy()])),
            many => (true, trf("{} files saved", &[&many.len()])),
        },
        Err(why) => (false, why.clone()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn halving_takes_the_mean() {
        let px = [[0u8; 4], [100; 4], [100; 4], [200; 4]].concat();
        assert_eq!(halved(2, 2, &px), (1, 1, vec![100; 4]));
    }

    #[test]
    fn what_can_be_done_fits_the_files() {
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(items(&s(&["D:\\a.zip"]))[..2], [Item::Unzip, Item::Archive(Packer::SevenZ)]);
        assert_eq!(items(&s(&["D:\\a.xyz"]))[0], Item::Archive(Packer::Zip));
        assert_eq!(items(&s(&["D:\\a.pdf", "D:\\b.pdf"]))[0], Item::Join);
        assert!(!items(&s(&["D:\\a.png"])).contains(&Item::Make(To::Png)));
        assert!(items(&s(&["D:\\a.heic"])).contains(&Item::Make(To::Jpg)));
        assert_eq!(Item::Less.choices(&s(&["D:\\a.mp4"])).unwrap().len(), 5);
    }
}
