use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use anyhow::{Context, ensure};
use ort::session::Session;
use ort::value::Tensor;
use reqwest::Client;
use rodio::Source;
use rustfft::{FftPlanner, num_complex::Complex};
use sha2::{Digest, Sha256};

use crate::stream::{self, Shared};

const BEAT_MODEL: (&str, &str, &str) = (
    "model_beat_this_final0_q8.onnx",
    "https://github.com/syrrnight/aveu/releases/download/AIModels/model_beat_this_final0_q8.onnx",
    "7801f9c1adfd5ff193f37ececa3320bf1fda1ddee2bf7de341cea4c25ffd0acd",
);
const VOCAL_MODEL: (&str, &str, &str) = (
    "model_vocals_umxhq_int8.onnx",
    "https://github.com/syrrnight/aveu/releases/download/AIModels/model_vocals_umxhq_int8.onnx",
    "a2be987b55a29bc149d3a6ae99b08175d81f85ee292a8ea21f96c3a473bc94cb",
);
const MAX_MODEL_BYTES: usize = 32 * 1024 * 1024;
const BEAT_RATE: u32 = 22_050;
const BEAT_FFT: usize = 1024;
const BEAT_HOP: usize = 441;
const BEAT_MELS: usize = 128;
const BEAT_FPS: f32 = BEAT_RATE as f32 / BEAT_HOP as f32;
const VOCAL_RATE: u32 = 44_100;
const VOCAL_FFT: usize = 4096;
const VOCAL_HOP: usize = 1024;
const VOCAL_BINS: usize = VOCAL_FFT / 2 + 1;
const VOCAL_FRAMES: usize = 960;
const VOCAL_SAMPLES: usize = 958 * VOCAL_HOP;

pub struct Models {
    beat: PathBuf,
    vocals: PathBuf,
}

pub struct Guidance {
    pub bpm: f32,
    pub mix_ms: u32,
}

struct Sessions {
    _environment: ort::environment::Environment,
    beat: Session,
    vocals: Session,
}

static SESSIONS: OnceLock<Mutex<Option<Sessions>>> = OnceLock::new();

fn ort_error(error: impl std::fmt::Display) -> anyhow::Error {
    anyhow::anyhow!(error.to_string())
}

pub async fn ensure_models(http: &Client, data_dir: &Path) -> anyhow::Result<Models> {
    let dir = data_dir.join("models");
    std::fs::create_dir_all(&dir)?;
    let (beat, vocals) = tokio::join!(
        ensure_model(http, &dir, BEAT_MODEL),
        ensure_model(http, &dir, VOCAL_MODEL),
    );
    Ok(Models {
        beat: beat?,
        vocals: vocals?,
    })
}

async fn ensure_model(
    http: &Client,
    dir: &Path,
    model: (&str, &str, &str),
) -> anyhow::Result<PathBuf> {
    let path = dir.join(model.0);
    if let Ok(bytes) = std::fs::read(&path)
        && hash(&bytes) == model.2
    {
        return Ok(path);
    }

    log::info!(
        "automix: downloading {} for this aveu desktop install",
        model.0
    );
    let mut response = http
        .get(model.1)
        .timeout(Duration::from_secs(90))
        .send()
        .await?
        .error_for_status()?;
    if response
        .content_length()
        .is_some_and(|size| size > MAX_MODEL_BYTES as u64)
    {
        anyhow::bail!("{} is larger than the allowed model size", model.0);
    }
    let mut bytes = Vec::with_capacity(
        response
            .content_length()
            .unwrap_or(0)
            .min(MAX_MODEL_BYTES as u64) as usize,
    );
    while let Some(chunk) = response.chunk().await? {
        ensure!(
            bytes.len() + chunk.len() <= MAX_MODEL_BYTES,
            "{} exceeded the allowed model size",
            model.0
        );
        bytes.extend_from_slice(&chunk);
    }
    ensure!(
        hash(&bytes) == model.2,
        "{} failed its SHA-256 check",
        model.0
    );

    let temporary = path.with_extension("onnx.part");
    std::fs::write(&temporary, bytes)?;
    if path.exists() {
        std::fs::remove_file(&path)?;
    }
    std::fs::rename(&temporary, &path).with_context(|| format!("installing {}", model.0))?;
    log::info!(
        "automix: {} is ready in the aveu desktop model folder",
        model.0
    );
    Ok(path)
}

fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

pub fn analyze(shared: std::sync::Arc<Shared>, models: &Models) -> anyhow::Result<Guidance> {
    let duration = shared.duration_ms as f32 / 1000.0;
    ensure!(
        duration >= 30.0,
        "track is too short for automix model analysis"
    );

    let seconds = duration.min(59.0);
    let offsets = if duration > seconds + 1.0 {
        vec![0.0, duration - seconds]
    } else {
        vec![0.0]
    };
    let mut windows = Vec::with_capacity(offsets.len());
    for offset in offsets {
        windows.push(decode_window(shared.clone(), offset, seconds)?);
    }

    let mut guard = SESSIONS.get_or_init(|| Mutex::new(None)).lock().unwrap();
    if guard.is_none() {
        let environment = ort::init()
            .with_name("aveu-automix")
            .with_telemetry(false)
            .build()
            .map_err(ort_error)?;
        let beat = Session::builder(&environment).map_err(ort_error)?;
        let beat = beat.with_intra_threads(2).map_err(ort_error)?;
        let mut beat = beat.with_inter_threads(1).map_err(ort_error)?;
        let beat = beat.commit_from_file(&models.beat).map_err(ort_error)?;
        let vocals = Session::builder(&environment).map_err(ort_error)?;
        let vocals = vocals.with_intra_threads(2).map_err(ort_error)?;
        let mut vocals = vocals.with_inter_threads(1).map_err(ort_error)?;
        let vocals = vocals.commit_from_file(&models.vocals).map_err(ort_error)?;
        *guard = Some(Sessions {
            _environment: environment,
            beat,
            vocals,
        });
    }
    let sessions = guard
        .as_mut()
        .expect("inference sessions were just initialized");

    let mut tempos = Vec::new();
    let mut tail_downbeats = Vec::new();
    for window in &windows {
        let features =
            beat_spectrogram(&resample_mono(&window.mono, window.sample_rate, BEAT_RATE))?;
        let grid = infer_beats(&mut sessions.beat, &features, window.offset)?;
        if let Some(bpm) = tempo(&grid.beats) {
            tempos.push(bpm);
        }
        if window.offset + seconds >= duration - 1.0 {
            tail_downbeats = grid.downbeats;
        }
    }
    let bpm = median(&mut tempos)
        .filter(|bpm| (40.0..=220.0).contains(bpm))
        .context("beat model did not find a stable tempo")?;

    let tail = windows
        .last()
        .expect("at least one audio window was decoded");
    let (left, right) = resample_stereo(&tail.left, &tail.right, tail.sample_rate, VOCAL_RATE);
    ensure!(
        left.len() >= VOCAL_SAMPLES && right.len() >= VOCAL_SAMPLES,
        "track is too short for vocal analysis"
    );
    let from = left.len() - VOCAL_SAMPLES;
    let vocal = infer_vocals(
        &mut sessions.vocals,
        &left[from..],
        &right[from..],
        16.0 * 60.0 / bpm,
    )?;

    let bars = if duration >= 240.0 { 16.0 } else { 8.0 };
    let base_ms = (bars * 4.0 * 60_000.0 / bpm)
        .clamp(4000.0, 45_000.0)
        .min((duration * 1000.0 / 3.0).max(40.0));
    let target_ms = if vocal >= 0.55 {
        base_ms * 0.65
    } else if vocal <= 0.15 {
        base_ms * 1.15
    } else {
        base_ms
    }
    .clamp(4000.0, 45_000.0)
    .min((duration * 1000.0 / 3.0).max(40.0));
    let mix_ms = tail_downbeats
        .into_iter()
        .map(|at| (duration - at) * 1000.0)
        .filter(|gap| (4000.0..=45_000.0).contains(gap) && *gap <= duration * 1000.0 / 3.0)
        .min_by(|a, b| (a - target_ms).abs().total_cmp(&(b - target_ms).abs()))
        .unwrap_or(target_ms)
        .round() as u32;

    Ok(Guidance { bpm, mix_ms })
}

struct AudioWindow {
    offset: f32,
    sample_rate: u32,
    left: Vec<f32>,
    right: Vec<f32>,
    mono: Vec<f32>,
}

fn decode_window(
    shared: std::sync::Arc<Shared>,
    offset: f32,
    seconds: f32,
) -> anyhow::Result<AudioWindow> {
    let mut decoder = stream::decoder(shared, true)?;
    if offset > 0.0 {
        decoder
            .try_seek(Duration::from_secs_f32(offset))
            .context("seeking to an automix analysis window")?;
    }
    let sample_rate = decoder.sample_rate().get();
    let channels = decoder.channels().get().max(1) as usize;
    let frames = (seconds * sample_rate as f32).ceil() as usize;
    let samples: Vec<f32> = decoder
        .by_ref()
        .take(frames.saturating_mul(channels))
        .collect();
    ensure!(
        !samples.is_empty(),
        "audio stream ended before the automix window could be decoded"
    );

    let mut left = Vec::with_capacity(samples.len() / channels);
    let mut right = Vec::with_capacity(samples.len() / channels);
    let mut mono = Vec::with_capacity(samples.len() / channels);
    for frame in samples.chunks_exact(channels) {
        let l = frame[0];
        let r = if channels > 1 { frame[1] } else { l };
        left.push(l);
        right.push(r);
        mono.push((l + r) * 0.5);
    }
    Ok(AudioWindow {
        offset,
        sample_rate,
        left,
        right,
        mono,
    })
}

fn resample_mono(input: &[f32], from: u32, to: u32) -> Vec<f32> {
    let len = resampled_len(input.len(), from, to);
    (0..len).map(|i| interpolate(input, i, from, to)).collect()
}

fn resample_stereo(left: &[f32], right: &[f32], from: u32, to: u32) -> (Vec<f32>, Vec<f32>) {
    let len = resampled_len(left.len().min(right.len()), from, to);
    (
        (0..len).map(|i| interpolate(left, i, from, to)).collect(),
        (0..len).map(|i| interpolate(right, i, from, to)).collect(),
    )
}

fn resampled_len(input: usize, from: u32, to: u32) -> usize {
    if input < 2 || from == 0 {
        return input;
    }
    (((input - 1) as u64 * u64::from(to)).div_ceil(u64::from(from)) + 1) as usize
}

fn interpolate(input: &[f32], index: usize, from: u32, to: u32) -> f32 {
    if input.is_empty() {
        return 0.0;
    }
    let position = index as f64 * f64::from(from) / f64::from(to.max(1));
    let left = (position.floor() as usize).min(input.len() - 1);
    let right = (left + 1).min(input.len() - 1);
    input[left] + (input[right] - input[left]) * (position - left as f64) as f32
}

struct BeatFeatures {
    frames: usize,
    values: Vec<f32>,
}

fn beat_spectrogram(input: &[f32]) -> anyhow::Result<BeatFeatures> {
    const PAD: usize = BEAT_FFT / 2;
    ensure!(
        input.len() > PAD + 1,
        "audio window is too short for the beat model"
    );
    let mut padded = vec![0.0; input.len() + 2 * PAD];
    for i in 0..PAD {
        padded[i] = input[PAD - i];
    }
    padded[PAD..PAD + input.len()].copy_from_slice(input);
    for i in 1..=PAD {
        padded[PAD + input.len() - 1 + i] = input[input.len() - 1 - i];
    }

    let filters = mel_filters();
    let window: Vec<f64> = (0..BEAT_FFT)
        .map(|i| 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / BEAT_FFT as f64).cos())
        .collect();
    let frames = (padded.len() - BEAT_FFT) / BEAT_HOP + 1;
    let mut values = vec![0.0; frames * BEAT_MELS];
    let mut planner = FftPlanner::<f64>::new();
    let fft = planner.plan_fft_forward(BEAT_FFT);
    let mut spectrum = vec![Complex::new(0.0, 0.0); BEAT_FFT];
    let norm = (BEAT_FFT as f64).sqrt();

    for frame in 0..frames {
        let start = frame * BEAT_HOP;
        for i in 0..BEAT_FFT {
            spectrum[i] = Complex::new(f64::from(padded[start + i]) * window[i], 0.0);
        }
        fft.process(&mut spectrum);
        for (mel, (first, weights)) in filters.iter().enumerate() {
            let energy: f64 = weights
                .iter()
                .enumerate()
                .map(|(k, weight)| spectrum[first + k].norm() / norm * weight)
                .sum();
            values[frame * BEAT_MELS + mel] = (1.0 + 1000.0 * energy.max(1e-10)).ln() as f32;
        }
    }
    Ok(BeatFeatures { frames, values })
}

fn hz_to_mel(hz: f64) -> f64 {
    let step = 200.0 / 3.0;
    let log_mel = 1000.0 / step;
    if hz >= 1000.0 {
        log_mel + (hz / 1000.0).ln() / (6.4_f64.ln() / 27.0)
    } else {
        hz / step
    }
}

fn mel_to_hz(mel: f64) -> f64 {
    let step = 200.0 / 3.0;
    let log_mel = 1000.0 / step;
    if mel >= log_mel {
        1000.0 * ((mel - log_mel) * (6.4_f64.ln() / 27.0)).exp()
    } else {
        step * mel
    }
}

fn mel_filters() -> Vec<(usize, Vec<f64>)> {
    let lo = hz_to_mel(30.0);
    let hi = hz_to_mel(11_000.0);
    (0..BEAT_MELS)
        .map(|m| {
            let edge = |i: usize| mel_to_hz(lo + (hi - lo) * i as f64 / (BEAT_MELS + 1) as f64);
            let (left, center, right) = (edge(m), edge(m + 1), edge(m + 2));
            let to_bin = |hz: f64| hz * BEAT_FFT as f64 / BEAT_RATE as f64;
            let first = to_bin(left).floor().max(0.0) as usize;
            let last = (to_bin(right).ceil() as usize).min(BEAT_FFT / 2);
            let weights = (first..=last)
                .map(|bin| {
                    let hz = bin as f64 * BEAT_RATE as f64 / BEAT_FFT as f64;
                    let rising = if center > left {
                        (hz - left) / (center - left)
                    } else {
                        0.0
                    };
                    let falling = if right > center {
                        (right - hz) / (right - center)
                    } else {
                        0.0
                    };
                    rising.min(falling).clamp(0.0, 1.0)
                })
                .collect();
            (first, weights)
        })
        .collect()
}

struct BeatGrid {
    beats: Vec<f32>,
    downbeats: Vec<f32>,
}

fn infer_beats(
    session: &mut Session,
    features: &BeatFeatures,
    offset: f32,
) -> anyhow::Result<BeatGrid> {
    const CHUNK: usize = 1500;
    const BORDER: usize = 6;
    let mut beat_logits = vec![0.0; features.frames];
    let mut down_logits = vec![0.0; features.frames];
    let stride = CHUNK - 2 * BORDER;
    let input_name = session.inputs()[0].name().to_owned();

    for start in (0..features.frames).step_by(stride) {
        let length = CHUNK.min(features.frames - start);
        if length <= 2 * BORDER && start > 0 {
            break;
        }
        let values = features.values[start * BEAT_MELS..(start + length) * BEAT_MELS].to_vec();
        let input =
            Tensor::<f32>::from_array(([1usize, length, BEAT_MELS], values)).map_err(ort_error)?;
        let outputs = session
            .run(ort::inputs! { input_name.as_str() => input })
            .map_err(ort_error)?;
        let (_, beat) = outputs[0].try_extract_tensor::<f32>().map_err(ort_error)?;
        let (_, down) = outputs[1].try_extract_tensor::<f32>().map_err(ort_error)?;
        let from = if start == 0 { 0 } else { BORDER };
        let to = if start + length >= features.frames {
            length
        } else {
            length - BORDER
        };
        beat_logits[start + from..start + to].copy_from_slice(&beat[from..to]);
        down_logits[start + from..start + to].copy_from_slice(&down[from..to]);
        if start + length >= features.frames {
            break;
        }
    }

    let beat_frames = peaks(&beat_logits);
    let beats: Vec<f32> = beat_frames.iter().map(|f| *f / BEAT_FPS + offset).collect();
    let downbeats = peaks(&down_logits)
        .into_iter()
        .filter_map(|f| {
            let time = f / BEAT_FPS + offset;
            beat_frames
                .iter()
                .min_by(|a, b| {
                    ((*a / BEAT_FPS + offset) - time)
                        .abs()
                        .total_cmp(&((*b / BEAT_FPS + offset) - time).abs())
                })
                .map(|beat| *beat / BEAT_FPS + offset)
        })
        .collect();
    Ok(BeatGrid { beats, downbeats })
}

fn peaks(logits: &[f32]) -> Vec<f32> {
    let mut found = Vec::<f32>::new();
    for i in 0..logits.len() {
        if logits[i] <= 0.0 {
            continue;
        }
        let from = i.saturating_sub(3);
        let to = (i + 3).min(logits.len() - 1);
        if (from..=to).all(|j| logits[j] <= logits[i]) {
            if let Some(last) = found.last_mut()
                && i as f32 - *last <= 1.0
            {
                *last = (*last + i as f32) * 0.5;
                continue;
            }
            found.push(i as f32);
        }
    }
    found
}

fn median(values: &mut [f32]) -> Option<f32> {
    if values.is_empty() {
        return None;
    }
    values.sort_by(f32::total_cmp);
    Some(values[values.len() / 2])
}

fn tempo(beats: &[f32]) -> Option<f32> {
    if beats.len() < 8 {
        return None;
    }
    let mut gaps: Vec<f32> = beats
        .windows(2)
        .map(|pair| pair[1] - pair[0])
        .filter(|gap| *gap > 0.0 && *gap < 2.0)
        .collect();
    let mut rough_gaps = gaps.clone();
    let rough = median(&mut rough_gaps)?;
    let mut kept: Vec<f32> = gaps
        .iter()
        .copied()
        .filter(|gap| (gap - rough).abs() <= rough * 0.2)
        .collect();
    let interval = if kept.len() >= 4 {
        median(&mut kept)
    } else {
        median(&mut gaps)
    }?;
    let bpm = 60.0 / interval;
    (40.0..=220.0).contains(&bpm).then_some(bpm)
}

fn infer_vocals(
    session: &mut Session,
    left: &[f32],
    right: &[f32],
    mix_seconds: f32,
) -> anyhow::Result<f32> {
    let left = reflect_pad(left, VOCAL_FFT / 2);
    let right = reflect_pad(right, VOCAL_FFT / 2);
    let frames = ((VOCAL_SAMPLES + 2 * (VOCAL_FFT / 2) - VOCAL_FFT) / VOCAL_HOP) + 1;
    ensure!(
        frames <= VOCAL_FRAMES,
        "vocal model input exceeds the supported window"
    );
    let mut input = vec![0.0; 2 * VOCAL_BINS * VOCAL_FRAMES];
    let window: Vec<f64> = (0..VOCAL_FFT)
        .map(|i| 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / VOCAL_FFT as f64).cos())
        .collect();
    let mut planner = FftPlanner::<f64>::new();
    let fft = planner.plan_fft_forward(VOCAL_FFT);
    let mut spectrum = vec![Complex::new(0.0, 0.0); VOCAL_FFT];
    for (channel, samples) in [&left, &right].into_iter().enumerate() {
        for frame in 0..frames {
            let start = frame * VOCAL_HOP;
            for i in 0..VOCAL_FFT {
                spectrum[i] = Complex::new(f64::from(samples[start + i]) * window[i], 0.0);
            }
            fft.process(&mut spectrum);
            for bin in 0..VOCAL_BINS {
                input[(channel * VOCAL_BINS + bin) * VOCAL_FRAMES + frame] =
                    spectrum[bin].norm() as f32;
            }
        }
    }

    let input_name = session.inputs()[0].name().to_owned();
    let tensor = Tensor::<f32>::from_array(([1usize, 2, VOCAL_BINS, VOCAL_FRAMES], input.clone()))
        .map_err(ort_error)?;
    let outputs = session
        .run(ort::inputs! { input_name.as_str() => tensor })
        .map_err(ort_error)?;
    let (_, target) = outputs[0].try_extract_tensor::<f32>().map_err(ort_error)?;
    let low = (200 * VOCAL_FFT) / VOCAL_RATE as usize;
    let high =
        (((4000 * VOCAL_FFT) as f32 / VOCAL_RATE as f32).ceil() as usize).min(VOCAL_BINS - 1);
    let count = ((mix_seconds.clamp(5.0, 18.0) * VOCAL_RATE as f32 / VOCAL_HOP as f32).ceil()
        as usize)
        .min(frames);
    let mut sum = 0.0;
    let mut values = 0usize;
    for frame in frames - count..frames {
        for channel in 0..2 {
            for bin in low..=high {
                let index = (channel * VOCAL_BINS + bin) * VOCAL_FRAMES + frame;
                let mix = input[index];
                if mix > 1e-6 {
                    sum += (target[index] / mix).clamp(0.0, 1.0);
                    values += 1;
                }
            }
        }
    }
    ensure!(values > 0, "vocal model returned an empty mask");
    Ok(sum / values as f32)
}

fn reflect_pad(input: &[f32], pad: usize) -> Vec<f32> {
    let mut out = vec![0.0; input.len() + 2 * pad];
    for i in 0..pad {
        out[i] = input[pad - i];
    }
    out[pad..pad + input.len()].copy_from_slice(input);
    for i in 1..=pad {
        out[pad + input.len() - 1 + i] = input[input.len() - 1 - i];
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resampling_interpolates_and_keeps_endpoints() {
        assert_eq!(resample_mono(&[0.0, 1.0], 2, 4), [0.0, 0.5, 1.0]);
        assert_eq!(resampled_len(2, 2, 4), 3);
    }

    #[test]
    fn beat_frontend_produces_finite_log_mel_frames() {
        let features = beat_spectrogram(&vec![0.0; BEAT_RATE as usize]).unwrap();
        assert_eq!(features.frames, 51);
        assert_eq!(features.values.len(), features.frames * BEAT_MELS);
        assert!(features.values.iter().all(|value| value.is_finite()));
    }

    #[test]
    fn tempo_finds_regular_half_second_beats() {
        let beats: Vec<f32> = (0..12).map(|index| index as f32 * 0.5).collect();
        assert_eq!(tempo(&beats), Some(120.0));
    }
}
