//! Sound and video into other formats, with Windows' own transcoder.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::Duration;

use windows::Foundation::{AsyncActionProgressHandler, AsyncActionWithProgressCompletedHandler, AsyncStatus};
use windows::Media::MediaProperties::{AudioEncodingQuality, MediaEncodingProfile, VideoEncodingQuality};
use windows::Media::Transcoding::{MediaTranscoder, TranscodeFailureReason};
use windows::Storage::StorageFile;
use windows::core::{HSTRING, Result};

use super::convert::To;
use crate::i18n::tr;
use crate::log;

/// How often a running job looks whether it should stop.
const LOOK: Duration = Duration::from_millis(100);
const SMALL_SIDE: f64 = 720.0;

fn profile(to: To) -> Result<MediaEncodingProfile> {
    match to {
        To::Mp3 => MediaEncodingProfile::CreateMp3(AudioEncodingQuality::High),
        To::M4a => MediaEncodingProfile::CreateM4a(AudioEncodingQuality::High),
        To::Flac => MediaEncodingProfile::CreateFlac(AudioEncodingQuality::High),
        To::Mp4 => MediaEncodingProfile::CreateMp4(VideoEncodingQuality::Auto),
        To::Mp4Small => MediaEncodingProfile::CreateMp4(VideoEncodingQuality::HD720p),
        _ => MediaEncodingProfile::CreateWav(AudioEncodingQuality::High),
    }
}

/// The size of a film of `w` × `h` with its short side at most 720, upright
/// or not; a smaller one isn't blown up. Encoders want even numbers.
fn small_size(w: u32, h: u32) -> (u32, u32) {
    let k = (SMALL_SIDE / f64::from(w.min(h).max(1))).min(1.0);
    let even = |v: u32| ((f64::from(v) * k / 2.0).round() as u32 * 2).max(2);
    (even(w), even(h))
}

/// Bits a second for a film made from `own` to `new` size: as many for each
/// point as it had, so that it does get smaller.
fn small_rate(rate: u32, own: (u32, u32), new: (u32, u32)) -> u32 {
    let points = |s: (u32, u32)| f64::from(s.0.max(1)) * f64::from(s.1.max(1));
    (f64::from(rate) * (points(new) / points(own)).min(1.0)) as u32
}

/// Keeps a smaller film's shape and spends no more on it than needed.
fn fit_small(profile: &MediaEncodingProfile, source: &StorageFile) -> Result<()> {
    let own = MediaEncodingProfile::CreateFromFileAsync(source)?.join()?.Video()?;
    let made = profile.Video()?;
    let (w, h) = (own.Width()?, own.Height()?);
    if w == 0 || h == 0 {
        return Ok(());
    }
    let new = small_size(w, h);
    made.SetWidth(new.0)?;
    made.SetHeight(new.1)?;
    let rate = small_rate(own.Bitrate()?, (w, h), new);
    if rate > 0 {
        made.SetBitrate(rate.min(made.Bitrate()?))?;
    }
    Ok(())
}

fn why(reason: TranscodeFailureReason) -> &'static str {
    match reason {
        TranscodeFailureReason::CodecNotFound => tr("Windows has no support for this file's format"),
        TranscodeFailureReason::InvalidProfile => tr("This file can't be made into that format"),
        _ => tr("This file couldn't be converted"),
    }
}

/// How to make a film or a sound smaller.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Less {
    /// 0: a little, 1: more, 2: most.
    Tier(u8),
    /// No bigger than this many megabytes.
    Under(u32),
}

/// Bits a second that fill `mb` megabytes in `seconds`, with room for the box
/// around them.
fn rate_for(mb: u32, seconds: f64) -> f64 {
    f64::from(mb) * 1024.0 * 1024.0 * 8.0 * 0.94 / seconds.max(1.0)
}

const TOO_LONG: &str = k!("It is too long for that size");

/// Short side and bits a second for a smaller film. `None`: too long for it.
fn film_plan(how: Less, own: (u32, u32), rate: u32, seconds: f64) -> Option<(u32, u32)> {
    let short = own.0.min(own.1);
    let scaled = |side: u32| {
        let k = (f64::from(side) / f64::from(short.max(1))).min(1.0);
        let even = |v: u32| ((f64::from(v) * k / 2.0).round() as u32 * 2).max(2);
        (even(own.0), even(own.1))
    };
    let (side, bits) = match how {
        Less::Tier(t) => {
            let side = [short, 720, 480][usize::from(t.min(2))];
            let new = scaled(side);
            let kept = small_rate(rate, own, new);
            (side, f64::from(kept) * if t == 0 { 0.6 } else { 0.8 })
        }
        Less::Under(mb) => {
            let bits = rate_for(mb, seconds) - 128_000.0;
            if bits < 100_000.0 {
                return None;
            }
            let side = if bits > 2_500_000.0 { 1080 } else if bits > 900_000.0 { 720 } else { 480 };
            (side, bits.min(f64::from(rate)))
        }
    };
    Some((side, bits as u32))
}

/// Bits a second for a smaller sound. `None`: too long for that size.
fn sound_plan(how: Less, seconds: f64) -> Option<u32> {
    match how {
        Less::Tier(t) => Some([192_000, 128_000, 96_000][usize::from(t.min(2))]),
        Less::Under(mb) => Some(rate_for(mb, seconds).min(320_000.0) as u32).filter(|&r| r >= 32_000),
    }
}

/// A smaller copy of `from` into `to_file` (there already, and empty): MP4 for
/// a film, MP3 for a sound.
pub fn shrink(from: &Path, to_file: &Path, how: Less, sound: bool) -> std::result::Result<(), String> {
    let run = || -> Result<Outcome> {
        let source = StorageFile::GetFileFromPathAsync(&HSTRING::from(from))?.join()?;
        let made = StorageFile::GetFileFromPathAsync(&HSTRING::from(to_file))?.join()?;
        let properties = source.Properties()?;
        let length = if sound {
            properties.GetMusicPropertiesAsync()?.join()?.Duration()?
        } else {
            properties.GetVideoPropertiesAsync()?.join()?.Duration()?
        };
        let seconds = length.duration as f64 / 10_000_000.0;
        let profile = if sound {
            let profile = MediaEncodingProfile::CreateMp3(AudioEncodingQuality::High)?;
            let Some(rate) = sound_plan(how, seconds) else { return Ok(Err(tr(TOO_LONG).into())) };
            profile.Audio()?.SetBitrate(rate)?;
            profile
        } else {
            let own = MediaEncodingProfile::CreateFromFileAsync(&source)?.join()?.Video()?;
            let (w, h, rate) = (own.Width()?, own.Height()?, own.Bitrate()?);
            let Some((side, bits)) = film_plan(how, (w, h), rate, seconds) else { return Ok(Err(tr(TOO_LONG).into())) };
            let profile = MediaEncodingProfile::CreateMp4(VideoEncodingQuality::HD720p)?;
            let video = profile.Video()?;
            let k = (f64::from(side) / f64::from(w.min(h).max(1))).min(1.0);
            let even = |v: u32| ((f64::from(v) * k / 2.0).round() as u32 * 2).max(2);
            if w > 0 && h > 0 {
                video.SetWidth(even(w))?;
                video.SetHeight(even(h))?;
            }
            if bits > 0 {
                video.SetBitrate(bits)?;
            }
            profile
        };
        transcode(&source, &made, &profile, &AtomicBool::new(false), &|_| {})
    };
    run().unwrap_or_else(|e| {
        log::debug(&format!("shrink: {e}"));
        Err(tr("This file couldn't be converted").into())
    })
}

/// Fills `to_file` (there already, and empty) from `from`. An empty error
/// means it was stopped.
pub fn convert(from: &Path, to_file: &Path, to: To, stop: &AtomicBool, progress: &(dyn Fn(f32) + Sync)) -> std::result::Result<(), String> {
    let done = run(from, to_file, to, stop, progress);
    done.unwrap_or_else(|e| {
        log::debug(&format!("convert: {e}"));
        Err(tr("This file couldn't be converted").into())
    })
}

type Outcome = std::result::Result<(), String>;

fn run(from: &Path, to_file: &Path, to: To, stop: &AtomicBool, progress: &(dyn Fn(f32) + Sync)) -> Result<Outcome> {
    let source = StorageFile::GetFileFromPathAsync(&HSTRING::from(from))?.join()?;
    let made = StorageFile::GetFileFromPathAsync(&HSTRING::from(to_file))?.join()?;
    let profile = profile(to)?;
    if to == To::Mp4Small {
        fit_small(&profile, &source)?;
    }
    transcode(&source, &made, &profile, stop, progress)
}

fn transcode(source: &StorageFile, made: &StorageFile, profile: &MediaEncodingProfile, stop: &AtomicBool, progress: &(dyn Fn(f32) + Sync)) -> Result<Outcome> {
    let coder = MediaTranscoder::new()?;
    let ready = coder.PrepareFileTranscodeAsync(source, made, profile)?.join()?;
    if !ready.CanTranscode()? {
        return Ok(Err(why(ready.FailureReason()?).into()));
    }
    let job = ready.TranscodeAsync()?;
    enum Word {
        Part(f64),
        Over(AsyncStatus),
    }
    let (say, hear) = channel();
    let over = say.clone();
    job.SetProgress(&AsyncActionProgressHandler::<f64>::new(move |_, p| {
        let _ = say.send(Word::Part(p));
        Ok(())
    }))?;
    job.SetCompleted(&AsyncActionWithProgressCompletedHandler::new(move |_, s| {
        let _ = over.send(Word::Over(s));
        Ok(())
    }))?;
    let mut stopping = false;
    loop {
        match hear.recv_timeout(LOOK) {
            Ok(Word::Part(p)) => progress((p / 100.0).clamp(0.0, 1.0) as f32),
            Ok(Word::Over(AsyncStatus::Completed)) => return Ok(Ok(())),
            Ok(Word::Over(_)) if stopping => return Ok(Err(String::new())),
            Ok(Word::Over(_)) | Err(RecvTimeoutError::Disconnected) => {
                job.GetResults()?;
                return Ok(Err(tr("This file couldn't be converted").into()));
            }
            Err(RecvTimeoutError::Timeout) => {}
        }
        if !stopping && stop.load(Ordering::Relaxed) {
            stopping = true;
            job.Cancel()?;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::convert::{Kind, Outcome, convert as convert_files};
    use super::*;

    /// Half a second of a tone: a sound file to convert.
    fn wav() -> Vec<u8> {
        let data: Vec<u8> = (0..22_050u32).flat_map(|i| ((f64::from(i) * 0.06).sin() * 8_000.0).to_le_bytes16()).collect();
        let mut b = b"RIFF".to_vec();
        b.extend((36 + data.len() as u32).to_le_bytes());
        b.extend(b"WAVEfmt ");
        b.extend(16u32.to_le_bytes());
        b.extend(1u16.to_le_bytes());
        b.extend(1u16.to_le_bytes());
        b.extend(44_100u32.to_le_bytes());
        b.extend(88_200u32.to_le_bytes());
        b.extend(2u16.to_le_bytes());
        b.extend(16u16.to_le_bytes());
        b.extend(b"data");
        b.extend((data.len() as u32).to_le_bytes());
        b.extend(data);
        b
    }

    trait Bytes16 {
        fn to_le_bytes16(self) -> [u8; 2];
    }
    impl Bytes16 for f64 {
        fn to_le_bytes16(self) -> [u8; 2] {
            (self as i16).to_le_bytes()
        }
    }

    #[test]
    fn a_sound_becomes_every_format_offered_for_sounds() {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
        }
        let dir = std::env::temp_dir().join(format!("np-media-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let from = dir.join("tone.wav");
        std::fs::write(&from, wav()).unwrap();
        let go = AtomicBool::new(false);
        let one = |p: &Path| vec![p.to_string_lossy().into_owned()];
        for to in [To::Mp3, To::M4a, To::Flac, To::Wav] {
            let o = convert_files(&one(&from), Kind::Sound, to, &go, &|_| {});
            assert_eq!((o.made.len(), o.why.as_str()), (1, ""), "{to:?}");
            assert!(o.made[0].ends_with(to.ending()) && std::fs::metadata(&o.made[0]).unwrap().len() > 1_000, "{to:?}");
        }
        // Not a sound at all: said plainly, and nothing is left behind.
        let bad = dir.join("bad.mp3");
        std::fs::write(&bad, b"no sound here").unwrap();
        let o = convert_files(&one(&bad), Kind::Sound, To::Wav, &go, &|_| {});
        assert!(o.made.is_empty() && o.failed == one(&bad) && !o.why.is_empty());
        // The five sounds and the bad one, as they were.
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 6);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_size_limit_sets_the_rate() {
        let (side, bits) = film_plan(Less::Under(25), (1920, 1080), 12_000_000, 60.0).unwrap();
        assert!(side == 1080 && bits > 2_500_000 && u64::from(bits + 128_000) * 60 / 8 < 25 << 20);
        assert_eq!(film_plan(Less::Under(10), (1920, 1080), 12_000_000, 3600.0), None);
        assert_eq!(sound_plan(Less::Under(10), 7200.0), None);
        assert_eq!(sound_plan(Less::Tier(1), 1.0), Some(128_000));
    }

    #[test]
    fn a_smaller_film_keeps_its_shape() {
        assert_eq!(small_size(1920, 1080), (1280, 720));
        assert_eq!(small_size(1080, 1920), (720, 1280));
        assert_eq!(small_size(2560, 1080), (1706, 720));
        // Already small: as it is, but even.
        assert_eq!(small_size(640, 360), (640, 360));
        assert_eq!(small_size(641, 361).0 % 2, 0);
        assert_eq!(small_rate(9_000_000, (1920, 1080), (1280, 720)), 4_000_000);
        assert_eq!(small_rate(1_000_000, (640, 360), (640, 360)), 1_000_000);
    }

    /// Live check (run with --ignored): the film at NP_FILM becomes every
    /// format offered for films, next to it, and stopping leaves nothing.
    #[test]
    #[ignore]
    fn a_film_is_converted_and_can_be_stopped() {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
        }
        let from = std::path::PathBuf::from(std::env::var("NP_FILM").expect("NP_FILM"));
        let files = vec![from.to_string_lossy().into_owned()];
        let there = || std::fs::read_dir(from.parent().unwrap()).unwrap().count();
        let before = there();
        let go = std::sync::Arc::new(AtomicBool::new(false));
        for to in [To::Mp4Small, To::Mp4, To::Mp3, To::Wav] {
            let steps = std::sync::atomic::AtomicU32::new(0);
            let t = std::time::Instant::now();
            let o = convert_files(&files, Kind::Video, to, &go, &|_| {
                steps.fetch_add(1, Ordering::Relaxed);
            });
            assert_eq!((o.made.len(), o.why.as_str()), (1, ""), "{to:?}");
            println!("{to:?}: {} steps, {:?}, {} bytes", steps.load(Ordering::Relaxed), t.elapsed(), std::fs::metadata(&o.made[0]).unwrap().len());
            std::fs::remove_file(&o.made[0]).unwrap();
        }
        let later = go.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(400));
            later.store(true, Ordering::Relaxed);
        });
        assert_eq!(convert_files(&files, Kind::Video, To::Mp4Small, &go, &|_| {}), Outcome { stopped: true, ..Default::default() });
        assert_eq!(there(), before);
    }
}
