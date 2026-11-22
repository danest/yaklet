//! Talking instead of typing: the microphone is recorded while Space is
//! held in an empty message box (or the mic button is on), and Whisper,
//! running on this computer, writes down what was said. Nothing leaves the
//! computer, so it costs nothing, and works offline.
//!
//! Whisper needs a model, downloaded once to the app's folder: the
//! multilingual large-v3-turbo, quantized to about 550 MB, run on the GPU
//! (Metal) on a Mac. The download is checked against its known size and
//! SHA-256, so a damaged or different file is never used.
//!
//! For trying it without a microphone, `YAKLET_FAKE_MIC` names a WAV file a
//! development build hears instead (see "Talking without a microphone" in
//! the README).

use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SizedSample};
use sha2::{Digest, Sha256};
use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

/// The model Whisper uses, and where it comes from.
pub const MODEL_FILE: &str = "ggml-large-v3-turbo-q5_0.bin";
const MODEL_URL: &str =
    "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3-turbo-q5_0.bin";
/// What the model is, to know it when it's downloaded.
pub const MODEL_BYTES: u64 = 574_041_195;
const MODEL_SHA256: &str = "394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2";

/// What Whisper hears: one channel, 16,000 samples a second.
pub const SAMPLE_RATE: u32 = 16_000;
/// Longest anything's recorded, in seconds: past that it stops.
pub const MAX_SECONDS: f32 = 300.0;
/// Quieter than this all through, a recording is taken for silence.
const SILENCE: f32 = 0.002;

/// Where the model is kept.
pub fn model_path() -> Option<PathBuf> {
    Some(
        dirs::config_dir()?
            .join("yaklet")
            .join("models")
            .join(MODEL_FILE),
    )
}

/// Whether the model is here, whole.
pub fn model_ready() -> bool {
    model_path()
        .and_then(|path| std::fs::metadata(path).ok())
        .is_some_and(|meta| meta.len() == MODEL_BYTES)
}

/// Downloads the model, saying how much of it has come with `progress`, and
/// checks it's the one expected before keeping it.
pub fn download_model(progress: impl Fn(u64)) -> Result<(), String> {
    let path = model_path().ok_or("There’s nowhere to keep it.")?;
    let folder = path.parent().ok_or("There’s nowhere to keep it.")?;
    std::fs::create_dir_all(folder).map_err(|error| error.to_string())?;
    let partial = path.with_extension("part");
    let response = ureq::get(MODEL_URL)
        .timeout(Duration::from_secs(60 * 30))
        .call()
        .map_err(|error| format!("It couldn’t be downloaded: {error}"))?;
    let mut body = response.into_reader();
    let mut file = std::fs::File::create(&partial).map_err(|error| error.to_string())?;
    let mut hash = Sha256::new();
    let mut got: u64 = 0;
    let mut buffer = vec![0u8; 1 << 16];
    loop {
        let read = body
            .read(&mut buffer)
            .map_err(|error| format!("The download stopped: {error}"))?;
        if read == 0 {
            break;
        }
        file.write_all(&buffer[..read])
            .map_err(|error| error.to_string())?;
        hash.update(&buffer[..read]);
        got += read as u64;
        if got > MODEL_BYTES {
            break;
        }
        progress(got);
    }
    drop(file);
    let sha = hex(&hash.finalize());
    if got != MODEL_BYTES || sha != MODEL_SHA256 {
        let _ = std::fs::remove_file(&partial);
        return Err("What was downloaded isn’t the model expected, so it wasn’t kept.".to_string());
    }
    std::fs::rename(&partial, &path).map_err(|error| error.to_string())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The microphone being recorded: dropped, it stops.
pub struct Recording {
    /// The stream from the microphone, or `None` for a pretend one.
    _stream: Option<cpal::Stream>,
    samples: Arc<Mutex<Vec<f32>>>,
    rate: u32,
    /// How loud it is just now, from 0 to 1, as `f32` bits.
    level: Arc<AtomicU32>,
    started: Instant,
}

impl Recording {
    /// Starts recording the microphone this computer uses by default.
    pub fn start() -> Result<Recording, String> {
        if cfg!(debug_assertions)
            && let Ok(path) = std::env::var("YAKLET_FAKE_MIC")
        {
            return Self::pretend(&path);
        }
        let device = cpal::default_host()
            .default_input_device()
            .ok_or("There’s no microphone.")?;
        let config = device
            .default_input_config()
            .map_err(|error| format!("The microphone can’t be used: {error}"))?;
        let samples = Arc::new(Mutex::new(Vec::new()));
        let level = Arc::new(AtomicU32::new(0));
        let channels = config.channels() as usize;
        let rate = config.sample_rate();
        let stream = match config.sample_format() {
            cpal::SampleFormat::F32 => {
                listen::<f32>(&device, &config.config(), channels, &samples, &level)
            }
            cpal::SampleFormat::I16 => {
                listen::<i16>(&device, &config.config(), channels, &samples, &level)
            }
            cpal::SampleFormat::I32 => {
                listen::<i32>(&device, &config.config(), channels, &samples, &level)
            }
            cpal::SampleFormat::U16 => {
                listen::<u16>(&device, &config.config(), channels, &samples, &level)
            }
            other => return Err(format!("The microphone’s sound ({other}) can’t be read.")),
        }?;
        stream
            .play()
            .map_err(|error| format!("The microphone can’t be used: {error}"))?;
        Ok(Recording {
            _stream: Some(stream),
            samples,
            rate,
            level,
            started: Instant::now(),
        })
    }

    /// A pretend microphone, which heard what's in a WAV file.
    fn pretend(path: &str) -> Result<Recording, String> {
        let mut reader = hound::WavReader::open(path).map_err(|error| error.to_string())?;
        let spec = reader.spec();
        let channels = spec.channels as usize;
        let interleaved: Vec<f32> = match spec.sample_format {
            hound::SampleFormat::Float => reader.samples::<f32>().filter_map(Result::ok).collect(),
            hound::SampleFormat::Int => {
                let scale = (1i64 << (spec.bits_per_sample - 1)) as f32;
                reader
                    .samples::<i32>()
                    .filter_map(Result::ok)
                    .map(|sample| sample as f32 / scale)
                    .collect()
            }
        };
        let mono = interleaved
            .chunks(channels.max(1))
            .map(|frame| frame.iter().sum::<f32>() / frame.len() as f32)
            .collect();
        Ok(Recording {
            _stream: None,
            samples: Arc::new(Mutex::new(mono)),
            rate: spec.sample_rate,
            level: Arc::new(AtomicU32::new(0.3f32.to_bits())),
            started: Instant::now(),
        })
    }

    /// How loud it is just now, from 0 to 1.
    pub fn level(&self) -> f32 {
        f32::from_bits(self.level.load(Ordering::Relaxed))
    }

    /// How long it's been recording.
    pub fn seconds(&self) -> f32 {
        self.started.elapsed().as_secs_f32()
    }

    /// Stops it: what it heard, as Whisper hears it.
    pub fn finish(self) -> Vec<f32> {
        let samples = std::mem::take(&mut *self.samples.lock().expect("samples"));
        to_whisper_rate(&samples, self.rate)
    }
}

/// Listens to `device`, keeping what it hears as one channel, and how loud.
fn listen<T>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    channels: usize,
    samples: &Arc<Mutex<Vec<f32>>>,
    level: &Arc<AtomicU32>,
) -> Result<cpal::Stream, String>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let (samples, level) = (samples.clone(), level.clone());
    let most = (MAX_SECONDS * config.sample_rate as f32) as usize;
    device
        .build_input_stream(
            *config,
            move |data: &[T], _: &cpal::InputCallbackInfo| {
                let mut kept = samples.lock().expect("samples");
                let mut loudness = 0.0f32;
                for frame in data.chunks(channels.max(1)) {
                    let mono = frame
                        .iter()
                        .map(|sample| f32::from_sample(*sample))
                        .sum::<f32>()
                        / frame.len() as f32;
                    loudness = loudness.max(mono.abs());
                    if kept.len() < most {
                        kept.push(mono);
                    }
                }
                level.store(loudness.min(1.0).to_bits(), Ordering::Relaxed);
            },
            |error| eprintln!("the microphone: {error}"),
            None,
        )
        .map_err(|error| match error.to_string() {
            ref said if said.to_lowercase().contains("permission") => {
                "yaklet isn’t allowed to use the microphone: allow it in System Settings, \
                 under Privacy & Security, then Microphone."
                    .to_string()
            }
            said => format!("The microphone can’t be used: {said}"),
        })
}

/// `samples`, at `rate` a second, as Whisper hears them: 16,000 a second.
/// Going down, each is the average of those it stands for, which keeps
/// what's too high to be kept from folding back as noise.
pub fn to_whisper_rate(samples: &[f32], rate: u32) -> Vec<f32> {
    if rate == SAMPLE_RATE || samples.is_empty() || rate == 0 {
        return samples.to_vec();
    }
    let ratio = rate as f64 / SAMPLE_RATE as f64;
    let count = (samples.len() as f64 / ratio).floor() as usize;
    (0..count)
        .map(|at| {
            let start = at as f64 * ratio;
            if ratio >= 1.0 {
                let from = start as usize;
                let to = ((start + ratio) as usize).clamp(from + 1, samples.len());
                samples[from..to].iter().sum::<f32>() / (to - from) as f32
            } else {
                let from = start.floor() as usize;
                let next = (from + 1).min(samples.len() - 1);
                let part = (start - from as f64) as f32;
                samples[from] * (1.0 - part) + samples[next] * part
            }
        })
        .collect()
}

/// Whisper, with its model loaded: loading takes a moment, so it's kept
/// while it's being used.
pub struct Transcriber {
    context: WhisperContext,
}

impl Transcriber {
    /// Loads the model, once it's downloaded.
    pub fn load() -> Result<Transcriber, String> {
        // Whisper's own log is for whoever works on it, not the terminal.
        whisper_rs::install_logging_hooks();
        let path = model_path().ok_or("There’s no speech model yet.")?;
        let context = WhisperContext::new_with_params(&path, WhisperContextParameters::default())
            .map_err(|error| format!("The speech model couldn’t be loaded: {error}"))?;
        Ok(Transcriber { context })
    }

    /// What was said in `samples` (one channel, 16,000 a second), in
    /// whatever language it was said in. Empty if nothing was.
    pub fn transcribe(&self, samples: &[f32]) -> Result<String, String> {
        if samples.iter().all(|sample| sample.abs() < SILENCE) {
            return Ok(String::new());
        }
        // Whisper wants at least a second.
        let mut heard = samples.to_vec();
        heard.resize(heard.len().max(SAMPLE_RATE as usize * 11 / 10), 0.0);
        let mut state = self
            .context
            .create_state()
            .map_err(|error| error.to_string())?;
        let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
        params.set_language(Some("auto"));
        params.set_n_threads(
            std::thread::available_parallelism()
                .map(|threads| threads.get().min(8))
                .unwrap_or(4) as i32,
        );
        params.set_no_context(true);
        params.set_suppress_blank(true);
        params.set_print_special(false);
        params.set_print_progress(false);
        params.set_print_realtime(false);
        params.set_print_timestamps(false);
        state
            .full(params, &heard)
            .map_err(|error| format!("It couldn’t be written down: {error}"))?;
        let text: Vec<String> = state
            .as_iter()
            .filter_map(|segment| segment.to_str_lossy().ok().map(|text| text.into_owned()))
            .collect();
        Ok(tidy(&text.join(" ")))
    }
}

/// What Whisper wrote, without what it writes for no words, such as
/// "[BLANK_AUDIO]" or "(silence)", and on one line.
pub fn tidy(text: &str) -> String {
    let mut kept = String::new();
    let mut depth = 0;
    for c in text.chars() {
        match c {
            '[' | '(' => depth += 1,
            ']' | ')' if depth > 0 => depth -= 1,
            _ if depth == 0 => kept.push(c),
            _ => {}
        }
    }
    kept.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn going_down_to_whisper_rate_averages() {
        let samples: Vec<f32> = (0..48).map(|n| (n % 3) as f32).collect();
        let down = to_whisper_rate(&samples, 48_000);
        assert_eq!(down.len(), 16);
        assert!(down.iter().all(|sample| (*sample - 1.0).abs() < 1e-6));
        assert_eq!(to_whisper_rate(&[0.5, 0.25], SAMPLE_RATE), vec![0.5, 0.25]);
        // Going up, it's drawn between.
        let up = to_whisper_rate(&[0.0, 1.0, 0.0, 1.0], 8_000);
        assert_eq!(up.len(), 8);
        assert!((up[1] - 0.5).abs() < 1e-6);
    }

    #[test]
    fn what_whisper_writes_for_no_words_goes() {
        assert_eq!(tidy(" [BLANK_AUDIO] "), "");
        assert_eq!(
            tidy("(silence) Hello  there\n friend."),
            "Hello there friend."
        );
        assert_eq!(tidy("Deploy it [music] now"), "Deploy it now");
    }

    /// Needs the model downloaded, and `say`, so it's run by hand:
    /// `cargo test -p yaklet whisper_hears -- --ignored`.
    #[test]
    #[ignore]
    fn whisper_hears_what_was_said() {
        let folder = std::env::temp_dir().join(format!("yaklet-voice-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let wav = folder.join("said.wav");
        let made = std::process::Command::new("say")
            .args(["-o"])
            .arg(&wav)
            .args([
                "--data-format=LEI16@16000",
                "Deploy the stats dashboard to Cloudflare.",
            ])
            .status()
            .unwrap();
        assert!(made.success());
        let heard = Recording::pretend(wav.to_str().unwrap()).unwrap().finish();
        let started = Instant::now();
        let text = Transcriber::load().unwrap().transcribe(&heard).unwrap();
        eprintln!("heard {text:?} in {:?}", started.elapsed());
        let text = text.to_lowercase();
        assert!(
            text.contains("deploy") && text.contains("dashboard"),
            "{text}"
        );
        let _ = std::fs::remove_dir_all(&folder);
    }
}
