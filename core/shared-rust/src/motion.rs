use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex, Weak};
use std::time::{Duration, Instant};

pub struct Frame {
    pub w: usize,
    pub h: usize,
    pub rgba: Vec<u8>,
}

pub struct Clip {
    pub path: PathBuf,
    pub duration: Option<Duration>,
}

impl Clip {
    pub fn read(path: PathBuf) -> Self {
        let duration = mp4ameta::Tag::read_with_path(&path, &mp4ameta::ReadConfig::NONE)
            .ok()
            .map(|tag| tag.duration())
            .filter(|duration| !duration.is_zero());
        Self { path, duration }
    }
}

pub struct Motion {
    latest: Mutex<Option<Arc<Frame>>>,
    version: AtomicU64,
    stop: Arc<AtomicBool>,
    paused: AtomicBool,
}

impl Motion {
    fn new() -> Self {
        Self { latest: Mutex::new(None), version: AtomicU64::new(0), stop: Arc::new(AtomicBool::new(false)), paused: AtomicBool::new(false) }
    }

    pub fn latest(&self) -> Option<(u64, Arc<Frame>)> {
        let frame = self.latest.lock().ok()?.clone()?;
        Some((self.version.load(Ordering::Acquire), frame))
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    pub fn set_paused(&self, paused: bool) {
        self.paused.store(paused, Ordering::Relaxed);
    }

    fn publish(&self, ctx: &egui::Context, w: usize, h: usize, rgba: Vec<u8>) {
        if let Ok(mut slot) = self.latest.lock() {
            *slot = Some(Arc::new(Frame { w, h, rgba }));
        }
        self.version.fetch_add(1, Ordering::Release);
        ctx.request_repaint();
    }
}

struct LoopClock { start: Instant }

impl LoopClock {
    fn new() -> Self { Self { start: Instant::now() } }

    fn wait_until(&mut self, motion: &Motion, due: Duration) -> bool {
        loop {
            if motion.stop.load(Ordering::Relaxed) { return false; }
            if motion.paused.load(Ordering::Relaxed) {
                let paused_at = Instant::now();
                while motion.paused.load(Ordering::Relaxed) && !motion.stop.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_millis(20));
                }
                self.start += paused_at.elapsed();
                continue;
            }
            let wait = due.saturating_sub(self.start.elapsed());
            if wait.is_zero() { return true; }
            std::thread::sleep(wait.min(Duration::from_millis(20)));
        }
    }
}

#[cfg(test)]
mod clock_tests {
    use super::*;
    #[test]
    fn decoder_dimensions_preserve_portrait_square_and_landscape_artwork() {
        assert_eq!(frame_size(1080, 1920), Some((720, 1280)));
        assert_eq!(frame_size(1920, 1080), Some((960, 540)));
        assert_eq!(frame_size(1080, 1080), Some((960, 960)));
        assert_eq!(frame_size(0, 1080), None);
        assert_eq!(frame_size(u32::MAX, u32::MAX), None);
    }
    #[test]
    fn a_paused_canvas_waits_and_stop_interrupts_it() {
        let motion = Arc::new(Motion::new());
        motion.set_paused(true);
        let (ready, started) = std::sync::mpsc::channel();
        let (done, finished) = std::sync::mpsc::channel();
        let worker = motion.clone();
        let thread = std::thread::spawn(move || {
            ready.send(()).unwrap();
            done.send(LoopClock::new().wait_until(&worker, Duration::ZERO)).unwrap();
        });
        started.recv().unwrap();
        assert!(finished.recv_timeout(Duration::from_millis(50)).is_err());
        motion.set_paused(false);
        assert!(finished.recv_timeout(Duration::from_secs(2)).unwrap());
        thread.join().unwrap();
        motion.set_paused(true);
        motion.stop();
        assert!(!LoopClock::new().wait_until(&motion, Duration::ZERO));
    }
}

impl Drop for Motion {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

pub fn supported() -> bool {
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        ffmpeg().is_some()
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        cfg!(windows)
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn ffmpeg() -> Option<&'static std::path::Path> {
    static EXE: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    EXE.get_or_init(|| {
        let path = std::env::var_os("PATH")?;
        std::env::split_paths(&path).map(|dir| dir.join("ffmpeg")).find(|file| file.is_file())
    }).as_deref()
}

static STREAMS: LazyLock<Mutex<HashMap<String, Weak<Motion>>>> = LazyLock::new(Default::default);

pub fn play(ctx: &egui::Context, master: &str, max_width: u32) -> Arc<Motion> {
    let key = format!("{max_width}:{master}");
    if let Ok(mut streams) = STREAMS.lock() {
        if let Some(m) = streams.get(&key).and_then(Weak::upgrade) {
            return m;
        }
        let motion = Arc::new(Motion::new());
        streams.insert(key, Arc::downgrade(&motion));
        let (this, ctx, url) = (motion.clone(), ctx.clone(), master.to_owned());
        let _ = std::thread::Builder::new().name("motion".into()).spawn(move || run(this, ctx, url, max_width));
        return motion;
    }
    Arc::new(Motion::new())
}

fn run(motion: Arc<Motion>, ctx: egui::Context, master: String, max_width: u32) {
    let Some(path) = fetch(&master, max_width) else {
        log::info!("apple: no motion clip downloaded");
        return;
    };
    decode(&motion, &path, &ctx, None);
}

pub fn video(ctx: &egui::Context, path: PathBuf, clock: Arc<crate::audio::AudioStatus>) -> Arc<Motion> {
    let motion = Arc::new(Motion::new());
    let (this, ctx) = (motion.clone(), ctx.clone());
    let _ = std::thread::Builder::new().name("video".into()).spawn(move || decode(&this, &path, &ctx, Some(&clock)));
    motion
}

fn fetch(master: &str, max_width: u32) -> Option<PathBuf> {
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().ok()?;
    rt.block_on(async {
        use sha1::{Digest, Sha1};
        let http = crate::proxy::http();
        let file = if master.contains(".m3u8") {
            let media = crate::apple::variant(&http, master, max_width).await?;
            crate::apple::media_file(&http, &media).await?
        } else {
            crate::tidal::sized(master, max_width)
        };
        let dir = crate::data_dir().join("motion");
        std::fs::create_dir_all(&dir).ok()?;
        let name = format!("{:x}", Sha1::digest(file.as_bytes()));
        let path = dir.join(format!("{}.mp4", &name[..32]));
        if std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0) > 1024 {
            return Some(path);
        }
        let mut response = http
            .get(&file)
            .timeout(Duration::from_secs(30))
            .send()
            .await
            .ok()?
            .error_for_status()
            .ok()?;
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.ok()? {
            if bytes.len() + chunk.len() > 128 * 1024 * 1024 { return None; }
            bytes.extend_from_slice(&chunk);
        }
        let tmp = path.with_extension("part");
        std::fs::write(&tmp, &bytes).ok()?;
        std::fs::rename(&tmp, &path).ok()?;
        log::info!("apple: motion clip {:.0} KB cached", bytes.len() as f64 / 1024.0);
        Some(path)
    })
}

#[cfg(windows)]
fn decode(motion: &Arc<Motion>, path: &std::path::Path, ctx: &egui::Context, clock: Option<&crate::audio::AudioStatus>) {
    use windows::Win32::Media::MediaFoundation::{MFShutdown, MFStartup, MFSTARTUP_FULL, MF_VERSION};
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
    unsafe {
        if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
            return;
        }
        if MFStartup(MF_VERSION, MFSTARTUP_FULL).is_err() {
            CoUninitialize();
            return;
        }
        let mut wide: Vec<u16> = path.to_string_lossy().encode_utf16().collect();
        wide.push(0);
        let url = windows::core::PCWSTR(wide.as_ptr());
        loop {
            if motion.stop.load(Ordering::Relaxed) || !play_once(motion, ctx, url, clock) {
                break;
            }
        }
        let _ = MFShutdown();
        CoUninitialize();
    }
}

#[cfg(windows)]
unsafe fn play_once(motion: &Motion, ctx: &egui::Context, url: windows::core::PCWSTR, clock: Option<&crate::audio::AudioStatus>) -> bool {
    use windows::Win32::Media::MediaFoundation::*;
    let played = unsafe {
        (|| -> windows::core::Result<bool> {
        let mut attrs = None;
        MFCreateAttributes(&mut attrs, 1)?;
        let attrs = attrs.unwrap();
        attrs.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1)?;
        let reader = MFCreateSourceReaderFromURL(url, &attrs)?;
        let stream = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
        reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)?;
        reader.SetStreamSelection(stream, true)?;
        let ty = MFCreateMediaType()?;
        ty.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        ty.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
        reader.SetCurrentMediaType(stream, None, &ty)?;
        let current = reader.GetCurrentMediaType(stream)?;
        let size = current.GetUINT64(&MF_MT_FRAME_SIZE)?;
        let (w, h) = ((size >> 32) as usize, (size & 0xffff_ffff) as usize);
        if w == 0 || h == 0 {
            return Ok(false);
        }
        let stride = current.GetUINT32(&MF_MT_DEFAULT_STRIDE).map(|s| s as i32).unwrap_or(-(w as i32 * 4));
        let row = w * 4;
        let mut loop_clock = LoopClock::new();
        let mut base: Option<i64> = None;
        let mut seeked: Option<i64> = None;
        if let Some(clock) = clock {
            let at = song_at(clock);
            if at >= 5_000_000 {
                seek(&reader, at)?;
                seeked = Some(at);
            }
        }
        let mut last = 0i64;
        loop {
            if motion.stop.load(Ordering::Relaxed) {
                return Ok(false);
            }
            let (mut flags, mut ts) = (0u32, 0i64);
            let mut sample: Option<IMFSample> = None;
            reader.ReadSample(stream, 0, None, Some(&mut flags), Some(&mut ts), Some(&mut sample))?;
            if flags & MF_SOURCE_READERF_ERROR.0 as u32 != 0 {
                return Ok(false);
            }
            if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                let Some(clock) = clock else { return Ok(true) };
                loop {
                    if motion.stop.load(Ordering::Relaxed) {
                        return Ok(false);
                    }
                    let at = song_at(clock);
                    if at + 10_000_000 < last {
                        seek(&reader, at)?;
                        seeked = Some(at);
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
                continue;
            }
            let Some(sample) = sample else { continue };
            last = ts;
            match clock {
                Some(clock) => {
                    if seeked.is_some_and(|to| ts < to - 5_000_000) {
                        continue;
                    }
                    let first = seeked.take().is_some() || motion.version.load(Ordering::Acquire) == 0;
                    if !first && !wait_for(&reader, motion, clock, ts)? {
                        seeked = Some(song_at(clock));
                        continue;
                    }
                }
                None => {
                    let base = *base.get_or_insert(ts);
                    let due = Duration::from_micros(((ts - base).max(0) / 10) as u64);
                    if !loop_clock.wait_until(motion, due) { return Ok(false); }
                }
            }
            let buffer = sample.ConvertToContiguousBuffer()?;
            let (mut src, mut len) = (std::ptr::null_mut(), 0u32);
            buffer.Lock(&mut src, None, Some(&mut len))?;
            let mut rgba = vec![0u8; row * h];
            if !src.is_null() && len as usize >= row * h {
                let data = std::slice::from_raw_parts(src, len as usize);
                let (stride, bottom_up) = layout(w, h, data.len(), stride);
                for y in 0..h {
                    let o = if bottom_up { h - 1 - y } else { y } * stride;
                    if o + row > data.len() {
                        break;
                    }
                    for x in 0..w {
                        let i = o + x * 4;
                        let j = (y * w + x) * 4;
                        rgba[j] = data[i + 2];
                        rgba[j + 1] = data[i + 1];
                        rgba[j + 2] = data[i];
                        rgba[j + 3] = 255;
                    }
                }
            }
            buffer.Unlock()?;
            if motion.version.load(Ordering::Acquire) == 0 {
                log::info!("apple: motion playing at {w}x{h}");
            }
            motion.publish(ctx, w, h, rgba);
        }
    })()
    };
    match played {
        Ok(ok) => ok,
        Err(e) => {
            log::warn!("apple: motion decode failed: {e}");
            false
        }
    }
}

pub fn drop_edit_lists(mp4: &mut [u8]) {
    fn children(d: &[u8], start: usize, end: usize) -> Vec<(usize, usize)> {
        let mut out = Vec::new();
        let mut i = start;
        while i + 8 <= end {
            let n = u32::from_be_bytes([d[i], d[i + 1], d[i + 2], d[i + 3]]) as usize;
            if n < 8 || i + n > end {
                break;
            }
            out.push((i, i + n));
            i += n;
        }
        out
    }
    let kind = |d: &[u8], at: usize| <[u8; 4]>::try_from(&d[at + 4..at + 8]).unwrap_or_default();
    for (m, m_end) in children(mp4, 0, mp4.len()) {
        if &kind(mp4, m) != b"moov" {
            continue;
        }
        for (t, t_end) in children(mp4, m + 8, m_end) {
            if &kind(mp4, t) != b"trak" {
                continue;
            }
            for (e, _) in children(mp4, t + 8, t_end) {
                if &kind(mp4, e) == b"edts" {
                    mp4[e + 4..e + 8].copy_from_slice(b"free");
                }
            }
        }
    }
}

#[cfg(windows)]
fn song_at(clock: &crate::audio::AudioStatus) -> i64 {
    clock.position_smooth().as_micros() as i64 * 10
}

#[cfg(windows)]
unsafe fn wait_for(reader: &windows::Win32::Media::MediaFoundation::IMFSourceReader, motion: &Motion, clock: &crate::audio::AudioStatus, ts: i64) -> windows::core::Result<bool> {
    loop {
        if motion.stop.load(Ordering::Relaxed) {
            return Ok(false);
        }
        let at = song_at(clock);
        if ts < at - 5_000_000 || ts > at + 20_000_000 {
            unsafe { seek(reader, at)? };
            return Ok(false);
        }
        if ts <= at {
            return Ok(true);
        }
        std::thread::sleep(Duration::from_micros(((ts - at) / 10).min(20_000) as u64));
    }
}

#[cfg(windows)]
unsafe fn seek(reader: &windows::Win32::Media::MediaFoundation::IMFSourceReader, to: i64) -> windows::core::Result<()> {
    use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
    let mut at = PROPVARIANT::default();
    unsafe {
        (*at.Anonymous.Anonymous).vt = windows::Win32::System::Variant::VT_I8;
        (*at.Anonymous.Anonymous).Anonymous.hVal = to.max(0);
        reader.SetCurrentPosition(&windows::core::GUID::zeroed(), &at)
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn decode(motion: &Arc<Motion>, path: &std::path::Path, ctx: &egui::Context, clock: Option<&crate::audio::AudioStatus>) {
    use std::io::Read;
    use std::process::{Command, Stdio};

    let Some(executable) = ffmpeg() else { return };
    let dimensions = Command::new(executable.with_file_name("ffprobe"))
        .args(["-v", "error", "-select_streams", "v:0", "-show_entries", "stream=width,height", "-of", "json"])
        .arg(path).stdin(Stdio::null()).output().ok()
        .and_then(|output| serde_json::from_slice::<serde_json::Value>(&output.stdout).ok())
        .and_then(|value| Some((value.pointer("/streams/0/width")?.as_u64()? as u32, value.pointer("/streams/0/height")?.as_u64()? as u32)))
        .and_then(|(width, height)| frame_size(width, height));
    let (width, height) = dimensions.unwrap_or((960, 540));
    const FRAME_TIME: Duration = Duration::from_nanos(1_000_000_000 / 24);
    let stopped = || motion.stop.load(Ordering::Relaxed);

    while !stopped() {
        let start_at = clock.map_or(Duration::ZERO, |clock| clock.position_smooth());
        let mut loop_clock = LoopClock::new();
        let mut command = Command::new(executable);
        command.args(["-loglevel", "error", "-nostdin", "-ss", &format!("{:.3}", start_at.as_secs_f64()), "-i"])
            .arg(path)
            .args(["-map", "0:v:0", "-an", "-sn", "-vf",
                &format!("fps=24,scale={width}:{height}:force_original_aspect_ratio=decrease:force_divisible_by=2,pad={width}:{height}:(ow-iw)/2:(oh-ih)/2"),
                "-pix_fmt", "rgba", "-f", "rawvideo", "pipe:1"])
            .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
        let Ok(mut decoder) = command.spawn() else { return };
        let mut output = decoder.stdout.take().expect("video decoder has piped output");
        let mut frame = vec![0; width * height * 4];
        let mut at = start_at;
        let mut published = false;
        let mut seek = false;
        while !stopped() && output.read_exact(&mut frame).is_ok() {
            if clock.is_none() {
                if !loop_clock.wait_until(motion, at) { break; }
                motion.publish(ctx, width, height, frame.clone());
                published = true;
                at += FRAME_TIME;
                continue;
            }
            let mut current = clock.map_or(Duration::ZERO, |clock| clock.position_smooth());
            if clock.is_some() && (current > at + Duration::from_millis(750) || at > current + Duration::from_secs(1)) {
                seek = true;
                break;
            }
            while !stopped() && current < at {
                std::thread::sleep((at - current).min(Duration::from_millis(20)));
                current = clock.map_or(Duration::ZERO, |clock| clock.position_smooth());
                if clock.is_some() && at > current + Duration::from_secs(1) {
                    seek = true;
                    break;
                }
            }
            if seek || stopped() {
                break;
            }
            motion.publish(ctx, width, height, frame.clone());
            published = true;
            at += FRAME_TIME;
        }
        drop(output);
        let _ = decoder.kill();
        let _ = decoder.wait();
        if stopped() || (!published && !seek) {
            return;
        }
        if !seek && let Some(clock) = clock {
            while !stopped() && clock.position_smooth() + Duration::from_secs(1) >= at {
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    }
}

#[cfg(any(test, target_os = "linux", target_os = "macos"))]
fn frame_size(width: u32, height: u32) -> Option<(usize, usize)> {
    if width == 0 || height == 0 || width > 16384 || height > 16384 { return None; }
    let scale = (960.0 / width as f32).min(1280.0 / height as f32).min(1.0);
    let even = |size: u32| (((size as f32 * scale) as usize / 2) * 2).max(2);
    Some((even(width), even(height)))
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
fn decode(_motion: &Arc<Motion>, _path: &std::path::Path, _ctx: &egui::Context, _clock: Option<&crate::audio::AudioStatus>) {}

#[cfg(windows)]
fn layout(w: usize, h: usize, len: usize, reported: i32) -> (usize, bool) {
    let row = w * 4;
    let bottom_up = reported < 0;
    let reported = if reported == 0 { row as i32 } else { reported }.unsigned_abs() as usize;
    let fits = |s: usize| s >= row && len % s == 0 && (h..h + 64).contains(&(len / s));
    if fits(reported) {
        return (reported, bottom_up);
    }
    for rows in h..h + 64 {
        let s = len / rows;
        if len % rows == 0 && s >= row && s <= row + 256 {
            return (s, bottom_up);
        }
    }
    (reported.max(row), bottom_up)
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn edit_lists_are_blanked_and_nothing_else() {
        let b = |kind: &[u8; 4], body: &[u8]| [&((body.len() + 8) as u32).to_be_bytes()[..], kind, body].concat();
        let trak = b(b"trak", &[b(b"tkhd", &[0; 4]), b(b"edts", &b(b"elst", &[1; 4])), b(b"mdia", &[2; 4])].concat());
        let mut mp4 = [b(b"ftyp", b"dash"), b(b"moov", &trak), b(b"mdat", b"edts")].concat();
        drop_edit_lists(&mut mp4);
        let text = String::from_utf8_lossy(&mp4);
        assert!(text.contains("free") && text.contains("elst") && text.contains("mdia"));
        assert_eq!(text.matches("edts").count(), 1);
    }

    #[test]
    #[ignore]
    fn decodes_a_cached_clip() {
        let dir = crate::data_dir().join("motion");
        let path = std::fs::read_dir(&dir)
            .expect("no motion cache")
            .flatten()
            .map(|e| e.path())
            .find(|p| p.extension().is_some_and(|e| e == "mp4"))
            .expect("no cached clip");
        let ctx = egui::Context::default();
        let motion = Arc::new(Motion::new());
        let this = motion.clone();
        std::thread::spawn(move || decode(&this, &path, &ctx, None));
        let start = Instant::now();
        while motion.latest().is_none() && start.elapsed() < Duration::from_secs(15) {
            std::thread::sleep(Duration::from_millis(50));
        }
        motion.stop();
        let (_, frame) = motion.latest().expect("no frame decoded");
        assert!(frame.w > 0 && frame.h > 0, "empty frame");
        assert_eq!(frame.rgba.len(), frame.w * frame.h * 4);
    }
}
