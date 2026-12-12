// Voice messages, as the desktop app makes and plays them (crates/app/src/
// voice.rs): recorded as a WAV file, 16 kHz, one channel, 16 bits, called
// "Voice message.wav", so the app plays them too; and one sound playing at
// a time, at the speed chosen for every sound.
import { useSyncExternalStore } from "react";

/** What a voice message's file is called (VOICE_FILE). */
export const VOICE_FILE = "Voice message.wav";
const SAMPLE_RATE = 16_000;
/** The longest a recording goes on (talking stops at 5 minutes). */
export const MOST_SECONDS = 5 * 60;
/** Louder than this, a 30 ms stretch could be speech, and this many such
 * stretches (300 ms) is speech (SPEECH_LEVEL, SPEECH_FRAMES). */
const SPEECH_LEVEL = 0.01;
const SPEECH_FRAMES = 10;

/** Whether a sound file plays in the message, as the app's player does:
 * not Opus or WebM, which the app can't play and which show as files. */
export function playable(contentType: string): boolean {
  const kind = contentType.split(";")[0].trim().toLowerCase();
  return [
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
  ].includes(kind);
}

/** How long a voice message is from its size alone, before it's fetched:
 * only one made as the app makes them (voice_length). */
export function voiceLength(name: string, contentType: string, size: number): number | undefined {
  return name === VOICE_FILE && contentType === "audio/wav" ? Math.max(0, size - 44) / (SAMPLE_RATE * 2) : undefined;
}

const TAP = `class Tap extends AudioWorkletProcessor {
  process(inputs) { const channel = inputs[0] && inputs[0][0]; if (channel) this.port.postMessage(channel.slice(0)); return true; }
}
registerProcessor("yaklet-tap", Tap);`;

/** What a recording came to: a voice message, or why there isn't one. */
export type Recorded = { wav: Blob } | { problem: string };

/** A recording going on. */
export class Recorder {
  private chunks: Float32Array[] = [];
  private samples = 0;
  private startedAt = Date.now();
  private stopped = false;
  /** Called once it reaches the longest a recording goes on. */
  onFull?: () => void;

  private constructor(
    private stream: MediaStream,
    private context: AudioContext,
    private nodes: AudioNode[],
  ) {}

  /** Asks for the microphone and starts recording. Throws what's wrong. */
  static async start(): Promise<Recorder> {
    if (!navigator.mediaDevices?.getUserMedia) throw new Error("This browser can't record sound here.");
    let stream: MediaStream;
    try {
      stream = await navigator.mediaDevices.getUserMedia({ audio: { channelCount: 1, echoCancellation: true, noiseSuppression: true } });
    } catch {
      throw new Error("The browser wasn't allowed the microphone. Allow it in the address bar, and try again.");
    }
    let context: AudioContext | undefined;
    try {
      context = new AudioContext();
      // Started suspended, as some browsers do, it would hear nothing.
      await context.resume();
      const url = URL.createObjectURL(new Blob([TAP], { type: "text/javascript" }));
      await context.audioWorklet.addModule(url);
      URL.revokeObjectURL(url);
      const source = context.createMediaStreamSource(stream);
      const tap = new AudioWorkletNode(context, "yaklet-tap");
      // Pulled through to the speakers, silently, so it runs everywhere.
      const silent = context.createGain();
      silent.gain.value = 0;
      source.connect(tap).connect(silent).connect(context.destination);
      const recorder = new Recorder(stream, context, [source, tap, silent]);
      tap.port.onmessage = (event: MessageEvent<Float32Array>) => recorder.hear(event.data);
      return recorder;
    } catch {
      for (const track of stream.getTracks()) track.stop();
      void context?.close();
      throw new Error("This browser can't record sound here.");
    }
  }

  private hear(chunk: Float32Array) {
    if (this.stopped) return;
    this.chunks.push(chunk);
    this.samples += chunk.length;
    if (this.samples / this.context.sampleRate >= MOST_SECONDS) {
      this.end();
      this.onFull?.();
    }
  }

  /** How long it's been going, in seconds. */
  seconds(): number {
    return this.stopped ? this.samples / this.context.sampleRate : Math.min((Date.now() - this.startedAt) / 1000, MOST_SECONDS);
  }

  private end() {
    if (this.stopped) return;
    this.stopped = true;
    for (const track of this.stream.getTracks()) track.stop();
    for (const node of this.nodes) node.disconnect();
    void this.context.close();
  }

  /** Stops, and gives back what was said as a voice message's WAV, or why
   * nothing's to be sent: nothing was heard, as the app decides. */
  stop(): Recorded {
    const rate = this.context.sampleRate;
    this.end();
    const all = new Float32Array(this.samples);
    let at = 0;
    for (const chunk of this.chunks) {
      all.set(chunk, at);
      at += chunk.length;
    }
    const samples = resample(all, rate, SAMPLE_RATE);
    if (samples.length && samples.every((sample) => sample === 0)) {
      return { problem: "Nothing came from the microphone. Check that the browser may use it." };
    }
    if (!hasSpeech(samples)) return { problem: "Nothing was heard, so nothing was sent." };
    return { wav: wav(samples) };
  }

  cancel() {
    this.end();
    this.chunks = [];
  }
}

/** Whether sound (at SAMPLE_RATE) holds speech rather than silence or the
 * room's hum: enough 30 ms stretches loud enough to be talking, 300 ms in
 * all (has_speech). */
function hasSpeech(samples: Float32Array): boolean {
  const frame = (SAMPLE_RATE * 3) / 100;
  let loud = 0;
  for (let start = 0; start < samples.length; start += frame) {
    const end = Math.min(samples.length, start + frame);
    let energy = 0;
    for (let i = start; i < end; i++) energy += samples[i] * samples[i];
    if (Math.sqrt(energy / (end - start)) > SPEECH_LEVEL) loud += 1;
    if (loud >= SPEECH_FRAMES) return true;
  }
  return false;
}

/** Sound at one rate, at another: each new sample the average of the old
 * ones it covers, which keeps what's too high for the new rate out. */
function resample(input: Float32Array, from: number, to: number): Float32Array {
  if (from === to) return input;
  const ratio = from / to;
  const out = new Float32Array(Math.floor(input.length / ratio));
  for (let i = 0; i < out.length; i++) {
    const start = Math.floor(i * ratio);
    const end = Math.min(input.length, Math.max(start + 1, Math.floor((i + 1) * ratio)));
    let sum = 0;
    for (let j = start; j < end; j++) sum += input[j];
    out[i] = sum / (end - start);
  }
  return out;
}

/** 16-bit, one channel, at SAMPLE_RATE, as the app writes them (write_wav). */
function wav(samples: Float32Array): Blob {
  const data = new DataView(new ArrayBuffer(44 + samples.length * 2));
  const text = (offset: number, value: string) => [...value].forEach((c, i) => data.setUint8(offset + i, c.charCodeAt(0)));
  text(0, "RIFF");
  data.setUint32(4, 36 + samples.length * 2, true);
  text(8, "WAVE");
  text(12, "fmt ");
  data.setUint32(16, 16, true);
  data.setUint16(20, 1, true);
  data.setUint16(22, 1, true);
  data.setUint32(24, SAMPLE_RATE, true);
  data.setUint32(28, SAMPLE_RATE * 2, true);
  data.setUint16(32, 2, true);
  data.setUint16(34, 16, true);
  text(36, "data");
  data.setUint32(40, samples.length * 2, true);
  samples.forEach((sample, i) => data.setInt16(44 + i * 2, Math.round(Math.max(-1, Math.min(1, sample)) * 32767), true));
  return new Blob([data.buffer], { type: "audio/wav" });
}

// --- Playing ---

export interface PlayerState {
  /** The file playing or paused, if any. */
  fileId?: string;
  paused: boolean;
  /** Where it's got to, and how long it is, in seconds, once known. */
  at: number;
  length?: number;
  /** Fetching it, the first time. */
  fetching: boolean;
  /** How fast every sound plays: 1, 1.5 or 2. */
  speed: number;
  /** A sound that turned out not to play. */
  broken: Set<string>;
}

const SPEED_KEY = "yaklet:play-speed";
/** How many fetched sounds are kept, to play again without fetching. */
const KEPT = 3;

function savedSpeed(): number {
  try {
    const speed = Number(localStorage.getItem(SPEED_KEY));
    return [1, 1.5, 2].includes(speed) ? speed : 1;
  } catch {
    return 1;
  }
}

/** A moment of silence, played inside the first click so Safari lets the
 * player play what's fetched after it. */
let silence: string | undefined;
function silent(): string {
  silence ??= URL.createObjectURL(wav(new Float32Array(SAMPLE_RATE / 20)));
  return silence;
}

/** The one sound playing, for every message: one audio element, so two
 * can never play at once. */
class Player {
  private state: PlayerState = { paused: true, at: 0, fetching: false, speed: 1, broken: new Set() };
  private element?: HTMLAudioElement;
  /** The address of the sound in the element, so events about anything
   * else (the silence, one replaced) are ignored. */
  private playing?: string;
  /** Fetched sounds, by file, the latest last. */
  private kept = new Map<string, string>();
  /** Counts what's been chosen, so a fetch for one chosen before is let go. */
  private chosen = 0;
  /** Which card started the sound, so only that one stops it as it goes. */
  owner?: symbol;
  private unlocked = false;
  private listeners = new Set<() => void>();
  private started = false;

  subscribe = (listener: () => void) => {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  };

  get = () => {
    if (!this.started && typeof window !== "undefined") {
      this.started = true;
      this.state = { ...this.state, speed: savedSpeed() };
    }
    return this.state;
  };

  private set(change: Partial<PlayerState>) {
    this.state = { ...this.state, ...change };
    for (const listener of this.listeners) listener();
  }

  private audio(): HTMLAudioElement {
    if (this.element) return this.element;
    const audio = new Audio();
    const current = () => !!this.playing && audio.src === this.playing;
    audio.onplay = () => current() && this.set({ paused: false });
    audio.onpause = () => current() && this.set({ paused: true });
    audio.ontimeupdate = () => current() && this.set({ at: audio.currentTime });
    audio.onloadedmetadata = () => current() && Number.isFinite(audio.duration) && this.set({ length: audio.duration });
    audio.onended = () => current() && this.set({ paused: true, at: 0 });
    audio.onerror = () => {
      if (!current() || !this.state.fileId) return;
      const broken = new Set(this.state.broken);
      broken.add(this.state.fileId);
      this.playing = undefined;
      this.set({ broken, fileId: undefined, fetching: false, paused: true });
    };
    this.element = audio;
    return audio;
  }

  /** Plays a sound, or pauses it if it's playing: fetched first, the first
   * time. Call it from the click itself. */
  async toggle(fileId: string, src: string, owner: symbol) {
    const audio = this.audio();
    const s = this.get();
    if (s.fileId === fileId) {
      if (s.fetching) return;
      if (audio.paused) await audio.play().catch(() => {});
      else audio.pause();
      return;
    }
    const chosen = ++this.chosen;
    audio.pause();
    this.playing = undefined;
    this.owner = owner;
    if (!this.unlocked) {
      this.unlocked = true;
      audio.src = silent();
      void audio.play().catch(() => {});
    }
    let url = this.kept.get(fileId);
    this.set({ fileId, paused: true, at: 0, length: undefined, fetching: !url });
    if (!url) {
      try {
        const answer = await fetch(src);
        if (!answer.ok) throw new Error();
        const blob = await answer.blob();
        if (chosen !== this.chosen) return;
        url = URL.createObjectURL(blob);
        this.keep(fileId, url);
      } catch {
        if (chosen === this.chosen) this.set({ fileId: undefined, fetching: false });
        return;
      }
    }
    if (chosen !== this.chosen) return;
    this.playing = url;
    audio.src = url;
    audio.playbackRate = this.state.speed;
    this.set({ fetching: false });
    await audio.play().catch(() => {});
  }

  /** Keeps a fetched sound, letting go of the oldest beyond a few. */
  private keep(fileId: string, url: string) {
    this.kept.delete(fileId);
    this.kept.set(fileId, url);
    for (const [old, oldUrl] of this.kept) {
      if (this.kept.size <= KEPT) break;
      if (oldUrl === this.playing) continue;
      URL.revokeObjectURL(oldUrl);
      this.kept.delete(old);
    }
  }

  /** Stops whatever's playing, as its message going does. */
  stop() {
    this.chosen += 1;
    this.owner = undefined;
    this.element?.pause();
    this.playing = undefined;
    if (this.state.fileId) this.set({ fileId: undefined, paused: true, at: 0, fetching: false });
  }

  /** Drop playback and the previous account's object URLs on sign-out. */
  forget() {
    this.stop();
    this.element?.removeAttribute("src");
    for (const url of this.kept.values()) URL.revokeObjectURL(url);
    this.kept.clear();
    this.set({ broken: new Set(), length: undefined });
  }

  /** 1×, 1.5×, 2×, and round again, for every sound. */
  nextSpeed() {
    const speed = this.get().speed < 1.25 ? 1.5 : this.state.speed < 1.75 ? 2 : 1;
    if (this.element) this.element.playbackRate = speed;
    try {
      localStorage.setItem(SPEED_KEY, String(speed));
    } catch {
      // Not remembered, then.
    }
    this.set({ speed });
  }
}

export const player = new Player();

const NOT_PLAYING: PlayerState = { paused: true, at: 0, fetching: false, speed: 1, broken: new Set() };

export function usePlayer(): PlayerState {
  return useSyncExternalStore(player.subscribe, player.get, () => NOT_PLAYING);
}
