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
//! What's said can also be sent as it is: a voice message, the recording as
//! a WAV file (16 kHz, one channel, as Whisper hears it), with what Whisper
//! wrote down as the message's text. [`Playing`] plays one back.
//!
//! For trying it without a microphone, `YAKLET_FAKE_MIC` names a WAV file a
//! development build hears instead (see "Talking without a microphone" in
//! the README).

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock, RwLockWriteGuard};
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SizedSample};
use sha2::{Digest, Sha256};
use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

/// The model Whisper uses, and where it comes from.
pub const MODEL_FILE: &str = "ggml-large-v3-turbo-q5_0.bin";
/// Pinned to the repository as it was, so the file can't change under it.
const MODEL_URL: &str = "https://huggingface.co/ggerganov/whisper.cpp/resolve/\
     5359861c739e955e79d9a303bcbc70fb988958b1/ggml-large-v3-turbo-q5_0.bin";
/// What the model is, to know it when it's downloaded.
pub const MODEL_BYTES: u64 = 574_041_195;
const MODEL_SHA256: &str = "394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2";

/// What Whisper hears: one channel, 16,000 samples a second.
pub const SAMPLE_RATE: u32 = 16_000;
/// Longest anything's recorded, in seconds: past that it stops.
pub const MAX_SECONDS: f32 = 300.0;
/// How long a stretch of sound is weighed at once, in samples (30 ms).
const FRAME: usize = SAMPLE_RATE as usize * 3 / 100;
/// Louder than this, a stretch could be speech...
const SPEECH_LEVEL: f32 = 0.01;
/// ...and this many such stretches (300 ms) is speech.
const SPEECH_FRAMES: usize = 10;
/// How much of the end is left out (60 ms): the click of letting go of the
/// key, not the end of what was said.
const KEY_CLICK: usize = SAMPLE_RATE as usize * 6 / 100;

/// One download of the model at a time, from any window.
static DOWNLOADING: AtomicBool = AtomicBool::new(false);

/// What a voice message's file is called.
pub const VOICE_FILE: &str = "Voice message.wav";
/// The bytes before a WAV file's sound, as `hound` writes them.
const WAV_HEADER: u64 = 44;

/// Writes `samples` (16,000 a second) to `path` as a WAV file, 16 bits a
/// sample: a voice message.
pub fn write_wav(samples: &[f32], path: &Path) -> Result<(), String> {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: SAMPLE_RATE,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::create(path, spec).map_err(|error| error.to_string())?;
    for sample in samples {
        let scaled = (sample.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
        writer
            .write_sample(scaled)
            .map_err(|error| error.to_string())?;
    }
    writer.finalize().map_err(|error| error.to_string())
}

/// Whether a file can be played here: any sound.
pub fn playable(content_type: &str) -> bool {
    // What symphonia decodes; not Opus or WebM, as phones and browsers
    // record, which show as files.
    const PLAYABLE: [&str; 13] = [
        "audio/wav",
        "audio/x-wav",
        "audio/wave",
        "audio/vnd.wave",
        "audio/mpeg",
        "audio/mp3",
        "audio/mp4",
        "audio/x-m4a",
        "audio/m4a",
        "audio/aac",
        "audio/flac",
        "audio/x-flac",
        "audio/aiff",
    ];
    let kind = content_type
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    PLAYABLE.contains(&kind.as_str())
}

/// Longest a sound's length is counted to when its file doesn't say.
const MAX_COUNTED: Duration = Duration::from_secs(3 * 60 * 60);

/// A sound file's bytes, shared rather than copied, to read as a file.
struct Shared(Arc<Vec<u8>>);

impl AsRef<[u8]> for Shared {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

type SoundDecoder = rodio::Decoder<std::io::Cursor<Shared>>;

/// A sound file, read and ready to play. Read off the main thread, as
/// anyone can share one and the decoder can panic on a damaged file.
pub struct Sound {
    decoder: Guarded,
    length: Option<Duration>,
}

/// Reads a sound file, and how long it is: from the file, or else by
/// counting it through. Any panic while reading is a sound that can't be
/// played.
pub fn read_sound(bytes: Arc<Vec<u8>>) -> Result<Sound, String> {
    use rodio::Source;
    let cant = || "It can’t be played.".to_string();
    let read = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let decoder =
            rodio::Decoder::new(std::io::Cursor::new(Shared(bytes.clone()))).map_err(|_| cant())?;
        let length = match decoder.total_duration() {
            Some(length) => Some(length),
            None => {
                let counting =
                    rodio::Decoder::new(std::io::Cursor::new(Shared(bytes))).map_err(|_| cant())?;
                let per_second =
                    u64::from(counting.sample_rate().get()) * u64::from(counting.channels().get());
                let most = MAX_COUNTED.as_secs() * per_second;
                let mut samples: u64 = 0;
                for _ in counting {
                    samples += 1;
                    if samples > most {
                        break;
                    }
                }
                (samples <= most && per_second > 0)
                    .then(|| Duration::from_secs_f64(samples as f64 / per_second as f64))
            }
        };
        Ok(Sound {
            decoder: Guarded {
                inner: decoder,
                broken: false,
            },
            length,
        })
    }));
    read.unwrap_or_else(|_| Err(cant()))
}

/// A decoder that ends where it would panic, rather than taking the
/// panic into the speakers' thread, which would end the app.
struct Guarded {
    inner: SoundDecoder,
    broken: bool,
}

impl Iterator for Guarded {
    type Item = rodio::Sample;

    fn next(&mut self) -> Option<rodio::Sample> {
        if self.broken {
            return None;
        }
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.inner.next())) {
            Ok(sample) => sample,
            Err(_) => {
                self.broken = true;
                None
            }
        }
    }
}

impl rodio::Source for Guarded {
    fn current_span_len(&self) -> Option<usize> {
        if self.broken {
            Some(0)
        } else {
            self.inner.current_span_len()
        }
    }

    fn channels(&self) -> rodio::ChannelCount {
        self.inner.channels()
    }

    fn sample_rate(&self) -> rodio::SampleRate {
        self.inner.sample_rate()
    }

    fn total_duration(&self) -> Option<Duration> {
        self.inner.total_duration()
    }
}

/// How long a voice message is, from its size alone, before it's fetched:
/// only for one this app made, whose sound is a known size a second.
pub fn voice_length(name: &str, content_type: &str, size: u64) -> Option<Duration> {
    (name == VOICE_FILE && content_type == "audio/wav").then(|| {
        Duration::from_secs_f64(size.saturating_sub(WAV_HEADER) as f64 / (SAMPLE_RATE as f64 * 2.0))
    })
}

/// A sound playing, or paused: dropped, it stops.
pub struct Playing {
    /// The file it is.
    pub file_id: String,
    _sink: rodio::MixerDeviceSink,
    player: rodio::Player,
    length: Option<Duration>,
    /// How fast it plays; the player's position when last asked, which is
    /// time passed rather than the sound's; and how far into the sound
    /// that came to.
    speed: std::cell::Cell<f32>,
    last_pos: std::cell::Cell<Duration>,
    sound_pos: std::cell::Cell<Duration>,
}

impl Playing {
    /// Plays `sound` at `speed` on this computer's speakers.
    pub fn start(file_id: &str, sound: Sound, speed: f32) -> Result<Playing, String> {
        let mut sink = rodio::DeviceSinkBuilder::open_default_sink()
            .map_err(|error| format!("Nothing can play sound just now: {error}"))?;
        sink.log_on_drop(false);
        let player = rodio::Player::connect_new(sink.mixer());
        player.set_speed(speed);
        // Tried in development without making a sound.
        if cfg!(debug_assertions) && std::env::var_os("YAKLET_SILENT_PLAYBACK").is_some() {
            player.set_volume(0.0);
        }
        player.append(sound.decoder);
        player.play();
        Ok(Playing {
            file_id: file_id.to_string(),
            _sink: sink,
            player,
            length: sound.length,
            speed: std::cell::Cell::new(speed),
            last_pos: std::cell::Cell::new(Duration::ZERO),
            sound_pos: std::cell::Cell::new(Duration::ZERO),
        })
    }

    /// How far it's got, in the sound's own time: at 2× a second passing
    /// is two of the sound.
    pub fn position(&self) -> Duration {
        let now = self.player.get_pos();
        let passed = now.saturating_sub(self.last_pos.get());
        self.last_pos.set(now);
        let at = self.sound_pos.get() + passed.mul_f32(self.speed.get());
        self.sound_pos.set(at);
        self.length.map_or(at, |length| at.min(length))
    }

    /// How long it is, if that's known.
    pub fn length(&self) -> Option<Duration> {
        self.length
    }

    pub fn paused(&self) -> bool {
        self.player.is_paused()
    }

    /// Pauses it, or plays it on from where it was.
    pub fn toggle(&self) {
        if self.player.is_paused() {
            self.player.play();
        } else {
            self.player.pause();
        }
    }

    /// Whether it's played to the end.
    pub fn finished(&self) -> bool {
        self.player.empty()
    }

    pub fn set_speed(&self, speed: f32) {
        // Counted at the old speed up to now.
        self.position();
        self.speed.set(speed);
        self.player.set_speed(speed);
    }
}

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
/// checks it's the one expected before keeping it. One at a time: another
/// while one's going is refused.
pub fn download_model(progress: impl Fn(u64)) -> Result<(), String> {
    if DOWNLOADING.swap(true, Ordering::SeqCst) {
        return Err("The speech model is downloading already.".to_string());
    }
    let path = model_path().ok_or_else(|| "There’s nowhere to keep it.".to_string());
    let result = path.and_then(|path| fetch_model(&path, &progress));
    DOWNLOADING.store(false, Ordering::SeqCst);
    result
}

fn fetch_model(path: &Path, progress: &impl Fn(u64)) -> Result<(), String> {
    let folder = path.parent().ok_or("There’s nowhere to keep it.")?;
    std::fs::create_dir_all(folder).map_err(|error| error.to_string())?;
    // However slow, it takes as long as it takes, unless it stalls.
    let agent = ureq::Agent::config_builder()
        .https_only(true)
        .timeout_connect(Some(Duration::from_secs(30)))
        .timeout_per_read(Some(Duration::from_secs(60)))
        .build()
        .new_agent();
    let response = agent
        .get(MODEL_URL)
        .call()
        .map_err(|error| format!("It couldn’t be downloaded: {error}"))?;
    let mut body = response.into_body().into_reader().take(MODEL_BYTES + 1);
    // Only publish a verified file. Separate processes never share a partial file.
    let mut file = tempfile::NamedTempFile::new_in(folder).map_err(|error| error.to_string())?;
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
            .map_err(|error| format!("It couldn’t be saved: {error}"))?;
        hash.update(&buffer[..read]);
        got += read as u64;
        if got > MODEL_BYTES {
            break;
        }
        progress(got);
    }
    if got != MODEL_BYTES || hex(&hash.finalize()) != MODEL_SHA256 {
        return Err("What was downloaded isn’t the model expected, so it wasn’t kept.".to_string());
    }
    file.as_file()
        .sync_all()
        .map_err(|error| error.to_string())?;
    file.persist(path).map_err(|error| error.to_string())?;
    Ok(())
}

/// Whether the model at `path` is the one expected, byte for byte.
fn model_whole(path: &Path) -> bool {
    let Ok(mut file) = std::fs::File::open(path) else {
        return false;
    };
    let mut hash = Sha256::new();
    let mut buffer = vec![0u8; 1 << 20];
    loop {
        match file.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => hash.update(&buffer[..read]),
            Err(_) => return false,
        }
    }
    hex(&hash.finalize()) == MODEL_SHA256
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
    /// What went wrong with the microphone, if it did, as it went.
    failed: Arc<Mutex<Option<String>>>,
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
        let failed = Arc::new(Mutex::new(None));
        let channels = config.channels() as usize;
        let rate = config.sample_rate();
        let into = Into {
            samples: &samples,
            level: &level,
            failed: &failed,
        };
        let stream = match config.sample_format() {
            cpal::SampleFormat::F32 => listen::<f32>(&device, &config.config(), channels, into),
            cpal::SampleFormat::I16 => listen::<i16>(&device, &config.config(), channels, into),
            cpal::SampleFormat::I32 => listen::<i32>(&device, &config.config(), channels, into),
            cpal::SampleFormat::U16 => listen::<u16>(&device, &config.config(), channels, into),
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
            failed,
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
            failed: Arc::default(),
        })
    }

    /// What went wrong with the microphone as it was recorded, if anything.
    pub fn failure(&self) -> Option<String> {
        self.failed.lock().ok()?.clone()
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

/// Where what's heard goes.
struct Into<'a> {
    samples: &'a Arc<Mutex<Vec<f32>>>,
    level: &'a Arc<AtomicU32>,
    failed: &'a Arc<Mutex<Option<String>>>,
}

/// Listens to `device`, keeping what it hears as one channel, how loud, and
/// what goes wrong.
fn listen<T>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    channels: usize,
    into: Into,
) -> Result<cpal::Stream, String>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let (samples, level, failed) = (
        into.samples.clone(),
        into.level.clone(),
        into.failed.clone(),
    );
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
            move |error| {
                eprintln!("the microphone: {error}");
                if let Ok(mut failed) = failed.lock() {
                    failed.get_or_insert_with(|| format!("The microphone stopped: {error}"));
                }
            },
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
/// while it's being used, one for the whole app.
struct Transcriber {
    context: WhisperContext,
}

/// The Whisper every window uses, once loaded.
static LOADED: RwLock<Option<Transcriber>> = RwLock::new(None);
static STOPPING: AtomicBool = AtomicBool::new(false);
/// Counts uses, so it's let go only after none for a while.
static USES: AtomicU64 = AtomicU64::new(0);

/// Hold a read lock for the whole job. Windows can share the model, and
/// shutdown can wait for all the Whisper states to be dropped.
fn with_transcriber<T>(run: impl FnOnce(&Transcriber) -> Result<T, String>) -> Result<T, String> {
    const STOPPED: &str = "Whisper stopped.";
    let mut loaded = LOADED.read().map_err(|_| STOPPED)?;
    if loaded.is_none() {
        drop(loaded);
        let mut cache = LOADED.write().map_err(|_| STOPPED)?;
        if cache.is_none() && !STOPPING.load(Ordering::Acquire) {
            *cache = Some(Transcriber::load()?);
        }
        loaded = RwLockWriteGuard::downgrade(cache);
    }
    if STOPPING.load(Ordering::Acquire) {
        return Err(STOPPED.into());
    }
    run(loaded.as_ref().ok_or(STOPPED)?)
}

pub fn preload() {
    let _ = with_transcriber(|_| Ok(()));
}

pub fn transcribe(samples: &[f32]) -> Result<String, String> {
    with_transcriber(|whisper| whisper.transcribe(samples))
}

/// Rust statics aren't dropped on exit. Release our GPU buffers before
/// ggml tears down its Metal device, including if we quit mid-dictation.
pub fn shutdown() {
    STOPPING.store(true, Ordering::Release);
    *LOADED.write().unwrap_or_else(|error| error.into_inner()) = None;
}

/// Notes a use: what [`let_go_unless_used`] is given, to know if there's
/// been another since.
pub fn used() -> u64 {
    USES.fetch_add(1, Ordering::SeqCst) + 1
}

/// Lets Whisper go, and the memory it holds, unless it's been used since
/// `use_`, or is being loaded just now.
pub fn let_go_unless_used(use_: u64) {
    if let Ok(mut loaded) = LOADED.try_write()
        && USES.load(Ordering::SeqCst) == use_
    {
        *loaded = None;
    }
}

/// Lets Whisper go after `wait`, unless it's used meanwhile, from here or
/// any window, even one that's closed by then.
pub fn let_go_after(wait: Duration) {
    let use_ = used();
    std::thread::spawn(move || {
        std::thread::sleep(wait);
        let_go_unless_used(use_);
    });
}

/// Whether `samples` (16,000 a second) hold speech, rather than silence or
/// the room's hum: enough 30 ms stretches loud enough to be talking.
pub fn has_speech(samples: &[f32]) -> bool {
    samples
        .chunks(FRAME)
        .filter(|frame| {
            let energy = frame.iter().map(|sample| sample * sample).sum::<f32>();
            (energy / frame.len() as f32).sqrt() > SPEECH_LEVEL
        })
        .count()
        >= SPEECH_FRAMES
}

/// Whether nothing at all came, not even the room: what a microphone gives
/// that the app isn't allowed to use.
pub fn all_zeros(samples: &[f32]) -> bool {
    !samples.is_empty() && samples.iter().all(|sample| *sample == 0.0)
}

impl Transcriber {
    /// Loads the model, once it's downloaded. One that won't load and isn't
    /// the one expected is removed, to be downloaded again.
    fn load() -> Result<Transcriber, String> {
        // Whisper's own log is for whoever works on it, not the terminal.
        whisper_rs::install_logging_hooks();
        let path = model_path().ok_or("There’s no speech model yet.")?;
        match WhisperContext::new_with_params(&path, WhisperContextParameters::default()) {
            Ok(context) => Ok(Transcriber { context }),
            Err(error) if !model_whole(&path) => {
                eprintln!("the speech model: {error}");
                let _ = std::fs::remove_file(&path);
                Err(DAMAGED.to_string())
            }
            Err(error) => Err(format!("The speech model couldn’t be loaded: {error}")),
        }
    }

    /// What was said in `samples` (one channel, 16,000 a second), in
    /// whatever language it was said in. Empty if nothing was.
    fn transcribe(&self, samples: &[f32]) -> Result<String, String> {
        // Not the click of letting go of the key.
        let heard = &samples[..samples.len().saturating_sub(KEY_CLICK)];
        if !has_speech(heard) {
            return Ok(String::new());
        }
        // Whisper wants at least a second.
        let mut heard = heard.to_vec();
        heard.resize(heard.len().max(SAMPLE_RATE as usize * 11 / 10), 0.0);
        let mut state = self
            .context
            .create_state()
            .map_err(|error| error.to_string())?;
        let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
        extern "C" fn stopping(_: *mut std::ffi::c_void) -> bool {
            STOPPING.load(Ordering::Acquire)
        }
        // SAFETY: the callback only reads an atomic with static lifetime.
        unsafe { params.set_abort_callback(Some(stopping)) };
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
        let text = tidy(&text.join(" "));
        // Only punctuation is no words.
        if !text.chars().any(char::is_alphanumeric) {
            return Ok(String::new());
        }
        Ok(text)
    }
}

/// What a model that won't load, and isn't the one expected, says.
pub const DAMAGED: &str = "The speech model was damaged, so it was removed: download it again.";

/// What Whisper writes for sounds that aren't words, as `[BLANK_AUDIO]`.
const NOT_WORDS: [&str; 16] = [
    "blank_audio",
    "blank audio",
    "silence",
    "music",
    "applause",
    "laughter",
    "laughs",
    "noise",
    "inaudible",
    "sound",
    "typing",
    "click",
    "clicking",
    "keyboard",
    "background noise",
    "no speech",
];

/// What Whisper wrote, without what it writes for sounds that aren't words
/// (a bracketed `[BLANK_AUDIO]`, `(music)` and the like, or all of it in
/// brackets), and on one line. Other brackets are kept: they were said.
pub fn tidy(text: &str) -> String {
    let trimmed = text.trim();
    let wrapped = |open: char, close: char| {
        trimmed.starts_with(open)
            && trimmed.ends_with(close)
            && trimmed[1..trimmed.len() - 1].find([open, close]).is_none()
    };
    if wrapped('[', ']') || wrapped('(', ')') {
        return String::new();
    }
    let mut kept = String::new();
    let mut rest = text;
    while let Some(at) = rest.find(['[', '(']) {
        let close = if rest[at..].starts_with('[') {
            ']'
        } else {
            ')'
        };
        let Some(length) = rest[at + 1..].find(close) else {
            break;
        };
        let inner = rest[at + 1..at + 1 + length].trim().to_lowercase();
        kept.push_str(&rest[..at]);
        if !NOT_WORDS.contains(&inner.as_str()) {
            kept.push_str(&rest[at..at + 2 + length]);
        }
        rest = &rest[at + 2 + length..];
    }
    kept.push_str(rest);
    kept.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_voice_message_is_written_and_known_by_its_length() {
        let folder = std::env::temp_dir().join(format!("yaklet-wav-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join(VOICE_FILE);
        // Two seconds of a tone.
        let tone: Vec<f32> = (0..SAMPLE_RATE * 2)
            .map(|n| 0.3 * ((n as f32) * 0.06).sin())
            .collect();
        write_wav(&tone, &path).unwrap();
        let size = std::fs::metadata(&path).unwrap().len();
        let length = voice_length(VOICE_FILE, "audio/wav", size).unwrap();
        assert!((length.as_secs_f64() - 2.0).abs() < 0.01, "{length:?}");
        // Read back, it's the same sound.
        let back = Recording::pretend(path.to_str().unwrap()).unwrap().finish();
        assert_eq!(back.len(), tone.len());
        assert!((back[100] - tone[100]).abs() < 0.001);
        assert!(voice_length("song.wav", "audio/wav", size).is_none());
        assert!(playable("audio/mpeg") && !playable("video/mp4"));
        assert!(!playable("audio/ogg") && !playable("audio/webm") && playable("audio/WAV"));
        // Read to play, it's as long as it is.
        let sound = read_sound(Arc::new(std::fs::read(&path).unwrap())).unwrap();
        let length = sound.length.unwrap();
        assert!((length.as_secs_f64() - 2.0).abs() < 0.01, "{length:?}");
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_damaged_sound_is_refused_rather_than_ending_the_app() {
        // A WAV header that says it's sampled zero times a second, which
        // makes the decoder panic.
        let mut wav = Vec::new();
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&36u32.to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
        wav.extend_from_slice(&1u16.to_le_bytes()); // one channel
        wav.extend_from_slice(&0u32.to_le_bytes()); // zero a second
        wav.extend_from_slice(&0u32.to_le_bytes());
        wav.extend_from_slice(&2u16.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&0u32.to_le_bytes());
        assert!(read_sound(Arc::new(wav)).is_err());
        assert!(read_sound(Arc::new(b"not a sound at all".to_vec())).is_err());
    }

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
        assert_eq!(tidy("(speaking in foreign language)"), "");
        // What was said in brackets stays, and so does a lone bracket.
        assert_eq!(
            tidy("I think (maybe) we should ship it"),
            "I think (maybe) we should ship it"
        );
        assert_eq!(
            tidy("Smile :( it's fine, really"),
            "Smile :( it's fine, really"
        );
    }

    #[test]
    fn only_speech_is_heard_as_speech() {
        let second = SAMPLE_RATE as usize;
        // Silence, and the room's faint hum, aren't.
        assert!(!has_speech(&vec![0.0; second * 2]));
        let hum: Vec<f32> = (0..second * 2)
            .map(|n| 0.005 * ((n as f32 * 0.37).sin()))
            .collect();
        assert!(!has_speech(&hum));
        // A click isn't either: too short.
        let mut click = vec![0.0; second];
        click[..second / 20]
            .iter_mut()
            .for_each(|sample| *sample = 0.5);
        assert!(!has_speech(&click));
        // Half a second of talking is.
        let talk: Vec<f32> = (0..second / 2)
            .map(|n| 0.1 * ((n as f32 * 0.05).sin()))
            .collect();
        assert!(has_speech(&talk));
        assert!(all_zeros(&[0.0, 0.0]) && !all_zeros(&[0.0, 0.001]) && !all_zeros(&[]));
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
        let text = transcribe(&heard);
        shutdown();
        assert!(LOADED.read().unwrap().is_none());
        assert!(transcribe(&heard).is_err());
        let text = text.unwrap();
        eprintln!("heard {text:?} in {:?}", started.elapsed());
        let text = text.to_lowercase();
        assert!(
            text.contains("deploy") && text.contains("dashboard"),
            "{text}"
        );
        let _ = std::fs::remove_dir_all(&folder);
    }
}
