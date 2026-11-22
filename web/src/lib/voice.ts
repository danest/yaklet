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
/** Quieter than this throughout is nothing heard. */
const HEARD = 0.01;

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

/** A recording going on. */
export class Recorder {
  private chunks: Float32Array[] = [];
  private samples = 0;
  private peak = 0;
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
    const context = new AudioContext();
    try {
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
      void context.close();
      throw new Error("This browser can't record sound here.");
    }
  }

  private hear(chunk: Float32Array) {
    if (this.stopped) return;
    this.chunks.push(chunk);
    this.samples += chunk.length;
    for (const sample of chunk) this.peak = Math.max(this.peak, Math.abs(sample));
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

  /** Stops, and gives back what was said as a voice message's WAV, or
   * nothing if nothing was heard. */
  stop(): Blob | undefined {
    const rate = this.context.sampleRate;
    this.end();
    if (this.peak < HEARD || !this.samples) return undefined;
    const all = new Float32Array(this.samples);
    let at = 0;
    for (const chunk of this.chunks) {
      all.set(chunk, at);
      at += chunk.length;
    }
    return wav(resample(all, rate, SAMPLE_RATE));
  }

  cancel() {
    this.end();
    this.chunks = [];
  }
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

function savedSpeed(): number {
  try {
    const speed = Number(localStorage.getItem(SPEED_KEY));
    return [1, 1.5, 2].includes(speed) ? speed : 1;
  } catch {
    return 1;
  }
}

/** The one sound playing, for every message. */
class Player {
  private state: PlayerState = { paused: true, at: 0, fetching: false, speed: 1, broken: new Set() };
  private audio?: HTMLAudioElement;
  private urls = new Map<string, string>();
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

  /** Plays a sound, or pauses it if it's playing: fetched first, the first time. */
  async toggle(fileId: string, src: string) {
    const s = this.get();
    if (s.fileId === fileId && this.audio) {
      if (this.audio.paused) await this.audio.play().catch(() => {});
      else this.audio.pause();
      return;
    }
    this.stop();
    this.set({ fileId, paused: true, at: 0, length: undefined, fetching: !this.urls.has(fileId) });
    let url = this.urls.get(fileId);
    if (!url) {
      try {
        const answer = await fetch(src);
        if (!answer.ok) throw new Error();
        url = URL.createObjectURL(await answer.blob());
        this.urls.set(fileId, url);
      } catch {
        if (this.state.fileId === fileId) this.set({ fileId: undefined, fetching: false });
        return;
      }
    }
    // Something else was chosen meanwhile.
    if (this.state.fileId !== fileId) return;
    const audio = new Audio(url);
    audio.playbackRate = this.state.speed;
    audio.onplay = () => this.set({ paused: false });
    audio.onpause = () => this.set({ paused: true });
    audio.ontimeupdate = () => this.set({ at: audio.currentTime });
    audio.onloadedmetadata = () => Number.isFinite(audio.duration) && this.set({ length: audio.duration });
    audio.onended = () => this.set({ paused: true, at: 0 });
    audio.onerror = () => {
      const broken = new Set(this.state.broken);
      broken.add(fileId);
      this.set({ broken, fileId: undefined, fetching: false });
    };
    this.audio = audio;
    this.set({ fetching: false });
    await audio.play().catch(() => {});
  }

  /** Stops whatever's playing, as opening another channel does. */
  stop() {
    if (this.audio) {
      this.audio.onpause = null;
      this.audio.pause();
      this.audio = undefined;
    }
    if (this.state.fileId) this.set({ fileId: undefined, paused: true, at: 0, fetching: false });
  }

  /** 1×, 1.5×, 2×, and round again, for every sound. */
  nextSpeed() {
    const speed = this.get().speed < 1.25 ? 1.5 : this.state.speed < 1.75 ? 2 : 1;
    if (this.audio) this.audio.playbackRate = speed;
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
