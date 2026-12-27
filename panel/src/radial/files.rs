//! NeoWindows: the radial menu's own file work, without Windows: ZIP, PDF,
//! and the picture formats Windows can't write.

use std::collections::BTreeSet;
use std::fs::File;
use std::io::{self, Cursor, Write};
use std::path::{Path, PathBuf};

use lopdf::{Document, Object, ObjectId, dictionary};
use zip::write::SimpleFileOptions;

/// No archive is unpacked past this much.
const MOST_UNPACKED: u64 = 20 << 30;
/// No PDF is split into more files than this.
const MOST_PAGES: usize = 500;

fn words(e: impl std::fmt::Display) -> String {
    e.to_string()
}

pub fn webp(w: u32, h: u32, rgba: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    image_webp::WebPEncoder::new(&mut out).encode(rgba, w, h, image_webp::ColorType::Rgba8).map_err(words)?;
    Ok(out)
}

pub fn gif(w: u32, h: u32, mut rgba: Vec<u8>) -> Result<Vec<u8>, String> {
    let (w, h) = (u16::try_from(w).map_err(words)?, u16::try_from(h).map_err(words)?);
    let mut out = Vec::new();
    {
        let mut encoder = gif::Encoder::new(&mut out, w, h, &[]).map_err(words)?;
        encoder.write_frame(&gif::Frame::from_rgba_speed(w, h, &mut rgba, 10)).map_err(words)?;
    }
    Ok(out)
}

/// An icon holding one PNG of at most 256 pixels a side.
pub fn ico(w: u32, h: u32, png: &[u8]) -> Vec<u8> {
    // 256 is written as 0.
    let side = |n: u32| if n >= 256 { 0 } else { n as u8 };
    let mut out = vec![0, 0, 1, 0, 1, 0, side(w), side(h), 0, 0, 1, 0, 32, 0];
    out.extend_from_slice(&(png.len() as u32).to_le_bytes());
    out.extend_from_slice(&22u32.to_le_bytes());
    out.extend_from_slice(png);
    out
}

/// Packs the files and folders into `out`, which must not be there yet.
pub fn zip(inputs: &[PathBuf], out: &Path, level: i64) -> Result<(), String> {
    let file = File::options().write(true).create_new(true).open(out).map_err(words)?;
    let mut to = zip::ZipWriter::new(file);
    let how = SimpleFileOptions::default().large_file(true).compression_level(Some(level));
    let mut taken = BTreeSet::new();
    let mut work: Vec<(PathBuf, String)> = Vec::new();
    for path in inputs {
        let Some(name) = path.file_name().map(|n| n.to_string_lossy().into_owned()) else { continue };
        // Two files of one name from different folders.
        let mut as_name = name.clone();
        let mut n = 2;
        while !taken.insert(as_name.to_lowercase()) {
            as_name = format!("{n} - {name}");
            n += 1;
        }
        work.push((path.clone(), as_name));
    }
    let done = (|| {
        while let Some((path, name)) = work.pop() {
            // Links aren't followed: they can lead anywhere, or in a circle.
            let kind = std::fs::symlink_metadata(&path).map_err(words)?.file_type();
            if kind.is_dir() {
                to.add_directory(format!("{name}/"), how).map_err(words)?;
                for entry in std::fs::read_dir(&path).map_err(words)? {
                    let entry = entry.map_err(words)?;
                    work.push((entry.path(), format!("{name}/{}", entry.file_name().to_string_lossy())));
                }
            } else if kind.is_file() && path != out {
                to.start_file(name, how).map_err(words)?;
                io::copy(&mut File::open(&path).map_err(words)?, &mut to).map_err(words)?;
            }
        }
        Ok::<(), String>(())
    })();
    let done = done.and_then(|()| to.finish().map_err(words)?.flush().map_err(words));
    if done.is_err() {
        let _ = std::fs::remove_file(out);
    }
    done
}

/// Unpacks into `dir`, which must not be there yet. Nothing lands outside it.
pub fn unzip(archive: &Path, dir: &Path) -> Result<(), String> {
    let mut from = zip::ZipArchive::new(File::open(archive).map_err(words)?).map_err(words)?;
    std::fs::create_dir(dir).map_err(words)?;
    let done = (|| {
        let mut room = MOST_UNPACKED;
        for i in 0..from.len() {
            let mut entry = from.by_index(i).map_err(words)?;
            let Some(inside) = entry.enclosed_name() else { return Err("unsafe path in the archive".to_string()) };
            let to = dir.join(inside);
            if entry.is_dir() {
                std::fs::create_dir_all(&to).map_err(words)?;
                continue;
            }
            if let Some(parent) = to.parent() {
                std::fs::create_dir_all(parent).map_err(words)?;
            }
            let mut file = File::options().write(true).create_new(true).open(&to).map_err(words)?;
            let got = io::copy(&mut io::Read::take(&mut entry, room), &mut file).map_err(words)?;
            room -= got;
            if room == 0 {
                return Err("the archive is too large".to_string());
            }
        }
        Ok(())
    })();
    if done.is_err() {
        let _ = std::fs::remove_dir_all(dir);
    }
    done
}

fn open_pdf(path: &Path) -> Result<Document, String> {
    let doc = Document::load(path).map_err(words)?;
    if doc.is_encrypted() {
        return Err("password protected".to_string());
    }
    Ok(doc)
}

fn bytes(doc: &mut Document) -> Result<Vec<u8>, String> {
    let mut out = Cursor::new(Vec::new());
    doc.save_to(&mut out).map_err(words)?;
    Ok(out.into_inner())
}

/// Writes onto the page what it takes from the tree above it, so the tree can go.
fn inherit(doc: &mut Document, page: ObjectId) -> Result<(), String> {
    for key in [b"Resources".as_slice(), b"MediaBox", b"CropBox", b"Rotate"] {
        let mut at = page;
        let mut found: Option<Object> = None;
        // A tree this deep is broken (or goes in a circle).
        for _ in 0..64 {
            let dict = doc.get_dictionary(at).map_err(words)?;
            if let Ok(value) = dict.get(key) {
                found = Some(value.clone());
                break;
            }
            match dict.get(b"Parent").and_then(Object::as_reference) {
                Ok(up) => at = up,
                Err(_) => break,
            }
        }
        if let Some(value) = found {
            doc.get_object_mut(page).and_then(Object::as_dict_mut).map_err(words)?.set(key, value);
        }
    }
    Ok(())
}

/// The pages of all of them, one document.
pub fn merge(files: &[PathBuf]) -> Result<Vec<u8>, String> {
    let mut out = Document::with_version("1.7");
    let mut next = 1;
    let mut pages = Vec::new();
    for file in files {
        let mut doc = open_pdf(file)?;
        doc.renumber_objects_with(next);
        next = doc.max_id + 1;
        for (_, page) in doc.get_pages() {
            inherit(&mut doc, page)?;
            pages.push(page);
        }
        out.objects.extend(doc.objects);
    }
    let (tree, catalog) = ((next, 0), (next + 1, 0));
    for &page in &pages {
        out.get_object_mut(page).and_then(Object::as_dict_mut).map_err(words)?.set("Parent", tree);
    }
    let kids: Vec<Object> = pages.iter().map(|&p| p.into()).collect();
    out.objects.insert(tree, dictionary! { "Type" => "Pages", "Count" => pages.len() as i64, "Kids" => kids }.into());
    out.objects.insert(catalog, dictionary! { "Type" => "Catalog", "Pages" => tree }.into());
    out.trailer.set("Root", catalog);
    out.max_id = next + 1;
    out.prune_objects();
    out.renumber_objects();
    out.compress();
    bytes(&mut out)
}

/// Each page as a document of its own, told to `keep` with its number.
pub fn split(file: &Path, mut keep: impl FnMut(usize, &[u8]) -> Result<(), String>) -> Result<(), String> {
    let doc = open_pdf(file)?;
    let numbers: Vec<u32> = doc.get_pages().into_keys().collect();
    if numbers.len() < 2 {
        return Err("only one page".to_string());
    }
    if numbers.len() > MOST_PAGES {
        return Err(format!("more than {MOST_PAGES} pages"));
    }
    for (i, &n) in numbers.iter().enumerate() {
        let mut one = doc.clone();
        let others: Vec<u32> = numbers.iter().copied().filter(|&m| m != n).collect();
        one.delete_pages(&others);
        one.prune_objects();
        keep(i + 1, &bytes(&mut one)?)?;
    }
    Ok(())
}

/// Packed tighter without losing anything; `None` when that saves nothing.
pub fn compress(file: &Path) -> Result<Option<Vec<u8>>, String> {
    let was = std::fs::metadata(file).map_err(words)?.len();
    let mut doc = open_pdf(file)?;
    doc.prune_objects();
    doc.renumber_objects();
    doc.compress();
    let out = bytes(&mut doc)?;
    // A saving under 3% isn't worth a second file.
    Ok(((out.len() as u64) * 100 < was * 97).then_some(out))
}

/// A PDF with its photographs made smaller: `recode` gets each JPEG and gives
/// a new one with its size. `None` when that saves nothing.
pub fn squeeze(file: &Path, mut recode: impl FnMut(&[u8]) -> Option<(Vec<u8>, u32, u32)>) -> Result<Option<Vec<u8>>, String> {
    let was = std::fs::metadata(file).map_err(words)?.len();
    let mut doc = open_pdf(file)?;
    let pictures: Vec<ObjectId> = doc.objects.iter().filter(|(_, o)| is_photo(&doc, o)).map(|(&id, _)| id).collect();
    for id in pictures {
        let Ok(stream) = doc.get_object_mut(id).and_then(Object::as_stream_mut) else { continue };
        let Some((jpeg, w, h)) = recode(&stream.content) else { continue };
        if jpeg.len() >= stream.content.len() {
            continue;
        }
        stream.dict.set("Width", i64::from(w));
        stream.dict.set("Height", i64::from(h));
        stream.dict.set("ColorSpace", Object::Name(b"DeviceRGB".to_vec()));
        stream.dict.set("BitsPerComponent", 8);
        stream.dict.set("Filter", Object::Name(b"DCTDecode".to_vec()));
        stream.dict.remove(b"DecodeParms");
        stream.set_content(jpeg);
    }
    doc.prune_objects();
    doc.renumber_objects();
    doc.compress();
    let out = bytes(&mut doc)?;
    Ok(((out.len() as u64) * 100 < was * 97).then_some(out))
}

/// An image stored as a plain JPEG in grey or RGB: what can be redone without
/// changing how it looks otherwise.
fn is_photo(doc: &Document, object: &Object) -> bool {
    let Ok(stream) = object.as_stream() else { return false };
    let dict = &stream.dict;
    let follow = |o: &Object| doc.dereference(o).ok().map(|(_, o)| o.clone());
    let name = |key: &[u8]| dict.get(key).ok().and_then(follow);
    let is = |o: Option<Object>, what: &[u8]| matches!(o, Some(Object::Name(n)) if n == what);
    let jpeg = match name(b"Filter") {
        Some(Object::Array(a)) => a.len() == 1 && is(follow(&a[0]), b"DCTDecode"),
        other => is(other, b"DCTDecode"),
    };
    let colours = match name(b"ColorSpace") {
        Some(Object::Name(n)) => n == b"DeviceRGB" || n == b"DeviceGray",
        Some(Object::Array(a)) if a.len() == 2 && is(follow(&a[0]), b"ICCBased") => {
            let parts = follow(&a[1]).and_then(|p| p.as_stream().ok().and_then(|s| s.dict.get(b"N").and_then(Object::as_i64).ok()));
            matches!(parts, Some(1 | 3))
        }
        _ => false,
    };
    jpeg && colours && is(name(b"Subtype"), b"Image") && !dict.has(b"Decode") && !dict.has(b"ImageMask") && !dict.has(b"Mask")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("neo-radial-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn pdf(path: &Path, widths: &[i64]) {
        let mut doc = Document::with_version("1.5");
        let tree = doc.new_object_id();
        let kids: Vec<Object> = widths.iter().map(|_| doc.add_object(dictionary! { "Type" => "Page", "Parent" => tree }).into()).collect();
        // The size is only on the tree, as some writers do it.
        let size: Vec<Object> = vec![0.into(), 0.into(), widths[0].into(), 100.into()];
        doc.objects.insert(tree, dictionary! { "Type" => "Pages", "Count" => widths.len() as i64, "Kids" => kids, "MediaBox" => size }.into());
        let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => tree });
        doc.trailer.set("Root", catalog);
        doc.save(path).unwrap();
    }

    #[test]
    fn pdfs_are_joined_and_split() {
        let d = folder("pdf");
        pdf(&d.join("a.pdf"), &[200, 200]);
        pdf(&d.join("b.pdf"), &[300]);
        let joined = merge(&[d.join("a.pdf"), d.join("b.pdf")]).unwrap();
        std::fs::write(d.join("ab.pdf"), &joined).unwrap();
        let doc = Document::load(d.join("ab.pdf")).unwrap();
        let widths: Vec<i64> = doc.get_pages().values().map(|&p| doc.get_dictionary(p).unwrap().get(b"MediaBox").unwrap().as_array().unwrap()[2].as_i64().unwrap()).collect();
        assert_eq!(widths, [200, 200, 300]);
        let mut parts = 0;
        split(&d.join("ab.pdf"), |_, b| {
            assert_eq!(Document::load_mem(b).unwrap().get_pages().len(), 1);
            parts += 1;
            Ok(())
        })
        .unwrap();
        assert_eq!(parts, 3);
        assert!(split(&d.join("b.pdf"), |_, _| Ok(())).is_err());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn a_zip_comes_back_as_it_went_in() {
        let d = folder("zip");
        std::fs::create_dir_all(d.join("klasör/iç")).unwrap();
        std::fs::write(d.join("klasör/iç/şğ.txt"), "merhaba").unwrap();
        std::fs::write(d.join("tek.txt"), "bir").unwrap();
        zip(&[d.join("klasör"), d.join("tek.txt")], &d.join("a.zip"), 6).unwrap();
        assert!(zip(&[d.join("tek.txt")], &d.join("a.zip"), 1).is_err(), "never over a file");
        unzip(&d.join("a.zip"), &d.join("out")).unwrap();
        assert_eq!(std::fs::read_to_string(d.join("out/klasör/iç/şğ.txt")).unwrap(), "merhaba");
        assert_eq!(std::fs::read_to_string(d.join("out/tek.txt")).unwrap(), "bir");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn photographs_in_a_pdf_are_redone() {
        let d = folder("squeeze");
        let mut doc = Document::with_version("1.5");
        let tree = doc.new_object_id();
        let photo = doc.add_object(lopdf::Stream::new(
            dictionary! { "Type" => "XObject", "Subtype" => "Image", "Width" => 10, "Height" => 10, "ColorSpace" => "DeviceGray", "BitsPerComponent" => 8, "Filter" => "DCTDecode" },
            vec![7; 50_000],
        ));
        let page = doc.add_object(dictionary! { "Type" => "Page", "Parent" => tree, "Resources" => dictionary! { "XObject" => dictionary! { "a" => photo } } });
        doc.objects.insert(tree, dictionary! { "Type" => "Pages", "Count" => 1, "Kids" => vec![page.into()] }.into());
        let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => tree });
        doc.trailer.set("Root", catalog);
        doc.save(d.join("a.pdf")).unwrap();
        let out = squeeze(&d.join("a.pdf"), |b| (b.len() == 50_000).then(|| (vec![1; 100], 5, 5))).unwrap().unwrap();
        let back = Document::load_mem(&out).unwrap();
        assert!(back.objects.values().filter_map(|o| o.as_stream().ok()).any(|s| s.content == vec![1; 100]));
        assert!(squeeze(&d.join("a.pdf"), |_| None).unwrap().is_none());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn pictures_windows_cannot_write() {
        let px = [255u8, 0, 0, 255].repeat(4);
        assert_eq!(&webp(2, 2, &px).unwrap()[8..12], b"WEBP");
        assert_eq!(&gif(2, 2, px).unwrap()[..3], b"GIF");
        assert_eq!(ico(256, 16, b"png")[6..8], [0, 16]);
    }
}
