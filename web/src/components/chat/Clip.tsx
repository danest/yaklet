import { useState, useEffect, useRef } from "react";
import { createPortal } from "react-dom";
import { clipType, clipFile } from "#/lib/clips";
import { Button, Problem } from "../ui";

export default function Clip({
  attach,
  close,
}: {
  attach: (file: File) => void;
  close: () => void;
}) {
  const ref = useRef<HTMLDialogElement>(null),
    player = useRef<HTMLVideoElement>(null);
  const [data] = useState<{
    closed?: boolean;
    stream?: MediaStream;
    recorder?: MediaRecorder;
    url?: string;
    timer?: ReturnType<typeof setInterval>;
  }>(() => ({}));
  const [file, set] = useState<File>(),
    [status, change] = useState("ready"),
    [error, fail] = useState(""),
    [seconds, tick] = useState(0);
  function release() {
    clearInterval(data.timer);
    data.stream?.getTracks().forEach((track) => track.stop());
    if (data.url) URL.revokeObjectURL(data.url);
  }
  useEffect(() => {
    const dialog = ref.current!;
    data.closed = false;
    dialog.showModal();
    return () => {
      data.closed = true;
      release();
      dialog.close();
    };
  }, []);
  async function record(screen: boolean) {
    fail("");
    change("waiting");
    tick(0);
    set(undefined);
    release();
    try {
      const mimeType =
        typeof MediaRecorder !== "undefined" &&
        clipType((t) => MediaRecorder.isTypeSupported(t));
      if (!mimeType)
        throw Error(
          "This browser can’t record clips. Attach an existing video instead.",
        );
      const stream = screen
        ? await navigator.mediaDevices.getDisplayMedia({
            video: true,
            audio: false,
          })
        : await navigator.mediaDevices.getUserMedia({
            video: { width: { ideal: 1280 } },
            audio: true,
          });
      data.stream = stream;
      if (data.closed) {
        release();
        return;
      }
      const video = player.current!;
      video.removeAttribute("src");
      video.srcObject = stream;
      video.muted = true;
      const recorder = (data.recorder = new MediaRecorder(stream, {
        mimeType,
        videoBitsPerSecond: 2000000,
      }));
      const chunks: Blob[] = [];
      let size = 0;
      const stop = () => {
        if (recorder.state !== "inactive") recorder.stop();
      };
      stream.getVideoTracks()[0].onended = stop;
      recorder.ondataavailable = (e) => {
        if (e.data.size) {
          chunks.push(e.data);
          size += e.data.size;
          if (size >= 90000000) stop();
        }
      };
      recorder.onerror = () => {
        fail("Recording interrupted.");
        stop();
      };
      recorder.onstop = () => {
        release();
        if (data.closed) return;
        video.srcObject = null;
        try {
          const f = clipFile(chunks, mimeType);
          data.url = URL.createObjectURL(f);
          video.src = data.url;
          video.muted = false;
          set(f);
          change("preview");
        } catch (e) {
          fail(String(e));
          change("ready");
        }
      };
      recorder.start(500);
      change("recording");
      const start = Date.now();
      data.timer = setInterval(() => {
        const elapsed = Math.floor((Date.now() - start) / 1000);
        tick(elapsed);
        if (elapsed >= 120) stop();
      }, 250);
    } catch (e) {
      release();
      if (!data.closed) {
        fail(String(e));
        change("ready");
      }
    }
  }
  return createPortal(
    <dialog
      data-desk
      ref={ref}
      aria-label="Record a clip"
      className="m-auto w-[min(94vw,460px)] space-y-3 rounded-xl bg-paper p-4 text-[13px] text-ink shadow-xl backdrop:bg-black/35"
      onCancel={close}
      onKeyDown={(e) => e.stopPropagation()}
    >
      <header className="flex items-center justify-between">
        <strong className="text-sm">Record a clip</strong>
        <Button variant="quiet" onClick={close}>
          Cancel
        </Button>
      </header>
      <p className="text-ink-soft">
        Up to two minutes. Review the clip on this device before attaching it to
        your draft.
      </p>
      <video
        ref={player}
        hidden={!file && status !== "recording"}
        className="max-h-[45dvh] w-full rounded-md bg-black"
        playsInline
        autoPlay={status === "recording"}
        controls={!!file}
      />
      {error && <Problem>{error}</Problem>}
      <div className="flex flex-wrap items-center gap-2">
        {status === "waiting" ? (
          "Waiting for permission…"
        ) : status === "recording" ? (
          <>
            <span className="text-coral">Recording · {seconds}s</span>
            <Button onClick={() => data.recorder?.stop()}>Stop</Button>
          </>
        ) : (
          <>
            {file && (
              <Button
                onClick={() => {
                  attach(file);
                  close();
                }}
              >
                Attach clip
              </Button>
            )}
            <Button variant="plain" onClick={() => record(false)}>
              Camera &amp; mic
            </Button>
            {typeof navigator.mediaDevices?.getDisplayMedia === "function" && (
              <Button variant="plain" onClick={() => record(true)}>
                Screen only
              </Button>
            )}
          </>
        )}
      </div>
    </dialog>,
    document.body,
  );
}
