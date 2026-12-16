// What a message shows besides its text, as the desktop app does: its
// images (one fitted, several as squares, each opening full size), files
// as cards, sounds to play, link previews, and an agent's work so far.
import { useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import type { FileInfo, ImageInfo, LinkPreview, Message, Work } from "#/lib/protocol";
import { fileBadge, fileKind, humanSize } from "#/lib/uploads";
import { VOICE_FILE, playable, player, usePlayer, voiceLength } from "#/lib/voice";
import { Icon, MiddleCut } from "./shared";

/** How big one image is shown at most, and each square of several. */
const SINGLE_IMAGE = [360, 280] as const;
const IMAGE_TILE = 150;

export function imagePath(workspaceId: string, id: string): string {
  return `/api/workspaces/${encodeURIComponent(workspaceId)}/images/${id}`;
}

export function filePath(workspaceId: string, id: string): string {
  return `/api/workspaces/${encodeURIComponent(workspaceId)}/files/${id}`;
}

/** Fits a width and height within a box, never larger than they are. */
export function fitted(width: number, height: number, most: number, mostDown: number): [number, number] {
  const scale = Math.min(1, most / Math.max(width, 1), mostDown / Math.max(height, 1));
  return [Math.max(1, Math.round(width * scale)), Math.max(1, Math.round(height * scale))];
}

export function Images({ images, workspaceId }: { images: ImageInfo[]; workspaceId: string }) {
  const [open, setOpen] = useState<number | undefined>();
  if (!images.length) return null;
  const tile = (image: ImageInfo, index: number, width: number, height: number) => (
    <button
      key={image.id}
      type="button"
      onClick={() => setOpen(index)}
      aria-label={`${image.name}, full size`}
      className="relative block shrink-0 cursor-zoom-in overflow-hidden rounded-lg border border-line bg-ground"
      style={{ width, height }}
    >
      <img src={imagePath(workspaceId, image.id)} alt={image.name} loading="lazy" className="size-full object-cover" />
      {image.content_type === "image/gif" && (
        <span className="absolute bottom-1.5 left-1.5 rounded bg-black/55 px-1 text-[10px] leading-[15px] font-bold text-white">GIF</span>
      )}
    </button>
  );
  return (
    <>
      {images.length === 1 ? (
        <div className="max-w-full pt-1">{tile(images[0], 0, ...fittedTo(images[0]))}</div>
      ) : (
        <div className="flex max-w-[462px] flex-wrap gap-1.5 pt-1">{images.map((image, index) => tile(image, index, IMAGE_TILE, IMAGE_TILE))}</div>
      )}
      {open !== undefined && <ImageViewer images={images} start={open} workspaceId={workspaceId} close={() => setOpen(undefined)} />}
    </>
  );
}

function fittedTo(image: ImageInfo): [number, number] {
  const most = typeof window !== "undefined" ? Math.min(SINGLE_IMAGE[0], window.innerWidth - 100) : SINGLE_IMAGE[0];
  return fitted(image.width, image.height, most, SINGLE_IMAGE[1]);
}

/** An image full size, over everything: ← and → step through the others
 * sent with it, Esc closes. */
export function ImageViewer({ images, start, workspaceId, close }: { images: ImageInfo[]; start: number; workspaceId: string; close: () => void }) {
  const [index, setIndex] = useState(start);
  const image = images[index];
  useEffect(() => {
    const key = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        event.stopPropagation();
        close();
      } else if (event.key === "ArrowRight") setIndex((n) => Math.min(images.length - 1, n + 1));
      else if (event.key === "ArrowLeft") setIndex((n) => Math.max(0, n - 1));
    };
    document.addEventListener("keydown", key, true);
    return () => document.removeEventListener("keydown", key, true);
  }, [close, images.length]);
  if (!image) return null;
  const src = imagePath(workspaceId, image.id);
  const button = "flex min-h-9 cursor-pointer items-center gap-1.5 rounded-md px-3 text-[14px] font-semibold text-white hover:bg-white/10";
  return createPortal(
    <div role="dialog" aria-label={image.name} className="fixed inset-0 z-50 flex flex-col bg-[#0b1220]/95" onClick={close}>
      {/* Its bar and arrows clear of the notch and the rounded corners. */}
      <div
        className="flex items-center gap-2 pt-[max(0.5rem,env(safe-area-inset-top))] pr-[max(0.75rem,env(safe-area-inset-right))] pb-2 pl-[max(0.75rem,env(safe-area-inset-left))] text-white"
        onClick={(event) => event.stopPropagation()}
      >
        <span className="min-w-0 flex-1 truncate text-[14px]">
          {image.name}
          <span className="text-white/60">
            {" "}
            · {image.width}×{image.height} · {humanSize(image.size)}
            {images.length > 1 && ` · ${index + 1} of ${images.length}`}
          </span>
        </span>
        <a href={src} download={image.name} className={`${button} no-underline`}>
          Download
        </a>
        <button type="button" onClick={close} aria-label="Close" className={button}>
          <Icon name="close" />
        </button>
      </div>
      <div className="relative flex min-h-0 flex-1 items-center justify-center p-4">
        <img src={src} alt={image.name} className="max-h-full max-w-full object-contain" onClick={(event) => event.stopPropagation()} />
        {index > 0 && (
          <button
            type="button"
            aria-label="Previous image"
            onClick={(event) => {
              event.stopPropagation();
              setIndex(index - 1);
            }}
            className="absolute left-[max(0.75rem,env(safe-area-inset-left))] flex size-10 cursor-pointer items-center justify-center rounded-full bg-white/10 text-[22px] text-white hover:bg-white/20"
          >
            ‹
          </button>
        )}
        {index < images.length - 1 && (
          <button
            type="button"
            aria-label="Next image"
            onClick={(event) => {
              event.stopPropagation();
              setIndex(index + 1);
            }}
            className="absolute right-[max(0.75rem,env(safe-area-inset-right))] flex size-10 cursor-pointer items-center justify-center rounded-full bg-white/10 text-[22px] text-white hover:bg-white/20"
          >
            ›
          </button>
        )}
      </div>
    </div>,
    document.body,
  );
}

/** A message's other files: sounds to play, the rest as cards. */
export function Files({ files, workspaceId }: { files: FileInfo[]; workspaceId: string }) {
  const { broken } = usePlayer();
  if (!files.length) return null;
  return (
    <div className="flex flex-col gap-1.5 pt-1">
      {files.map((file) =>
        ["video/mp4", "video/webm"].includes(file.content_type) ? (
          <div key={file.id} className="max-w-md space-y-1">
            <video className="max-h-80 max-w-full rounded-md bg-black" aria-label={file.name} controls playsInline preload="none" src={filePath(workspaceId,file.id)} />
            <a href={filePath(workspaceId,file.id)} download={file.name} className="text-xs text-blue hover:underline">Download {file.name}</a>
          </div>
        ) : playable(file.content_type) && !broken.has(file.id) ? (
          <SoundCard key={file.id} file={file} workspaceId={workspaceId} />
        ) : (
          <FileCard key={file.id} file={file} workspaceId={workspaceId} />
        ),
      )}
    </div>
  );
}

export function FileBadge({ name }: { name: string }) {
  const badge = fileBadge(name);
  return (
    <span className="flex h-9 w-9 shrink-0 items-center justify-center rounded-md text-[10px] font-bold" style={{ color: badge.strong, background: badge.pale }}>
      {badge.label}
    </span>
  );
}

function FileCard({ file, workspaceId }: { file: FileInfo; workspaceId: string }) {
  const src = filePath(workspaceId, file.id);
  return (
    <a
      href={src}
      download={file.name}
      title={`Download ${file.name}`}
      className="flex w-fit max-w-full min-w-0 flex-col overflow-hidden rounded-lg border border-line text-ink no-underline hover:bg-blue-tint sm:max-w-[320px]"
    >
      {file.preview && (
        <img
          src={imagePath(workspaceId, file.preview.id)}
          alt=""
          loading="lazy"
          width={fitted(file.preview.width, file.preview.height, 302, 200)[0]}
          height={fitted(file.preview.width, file.preview.height, 302, 200)[1]}
          className="border-b border-line bg-paper object-contain"
        />
      )}
      <span className="flex items-center gap-2.5 px-3 py-2">
        <FileBadge name={file.name} />
        <span className="min-w-0 flex-1">
          <MiddleCut text={file.name} className="text-[14px] font-semibold" />
          <span className="block text-[12px] text-ink-soft">
            {fileKind(file.name)} · {humanSize(file.size)}
          </span>
        </span>
        <span className="text-ink-soft">
          <DownloadMark />
        </span>
      </span>
    </a>
  );
}

function DownloadMark() {
  return (
    <svg aria-hidden="true" viewBox="0 0 16 16" width="16" height="16" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round">
      <path d="M8 2.5v8M4.5 7 8 10.5 11.5 7M3 13.5h10" />
    </svg>
  );
}

function clock(seconds: number): string {
  const whole = Math.floor(seconds);
  return `${Math.floor(whole / 60)}:${String(whole % 60).padStart(2, "0")}`;
}

/** A sound in a message: play and pause, how far it's got, how long it is,
 * how fast every sound plays, and saving it. */
function SoundCard({ file, workspaceId }: { file: FileInfo; workspaceId: string }) {
  const state = usePlayer();
  const mine = state.fileId === file.id;
  const on = mine && !state.paused;
  const length = (mine ? state.length : undefined) ?? voiceLength(file.name, file.content_type, file.size);
  const at = mine ? state.at : 0;
  const fraction = length ? Math.min(1, Math.max(0, at / length)) : 0;
  const time = mine && length ? `${clock(at)} / ${clock(length)}` : length ? clock(length) : mine ? clock(at) : humanSize(file.size);
  const src = filePath(workspaceId, file.id);
  // Nothing plays that can't be seen: this card stops what it started as
  // it goes, not what the same sound's card elsewhere (a thread) did.
  const owner = useRef(Symbol(file.id)).current;
  useEffect(() => () => {
    if (player.owner === owner) player.stop();
  }, [owner]);
  return (
    <div className="flex w-[320px] max-w-full items-center gap-3 rounded-lg border border-line px-3 py-2">
      <button
        type="button"
        title={on ? "Pause" : "Play"}
        aria-label={on ? "Pause" : "Play"}
        onClick={() => void player.toggle(file.id, src, owner)}
        className="flex size-9 shrink-0 cursor-pointer items-center justify-center rounded-full bg-blue text-white"
      >
        {on ? (
          <svg aria-hidden="true" viewBox="0 0 16 16" width="14" height="14" fill="currentColor">
            <rect x="4" y="3" width="3" height="10" rx="1" />
            <rect x="9" y="3" width="3" height="10" rx="1" />
          </svg>
        ) : (
          <svg aria-hidden="true" viewBox="0 0 16 16" width="14" height="14" fill="currentColor">
            <path d="M5 3.2v9.6a.6.6 0 0 0 .9.5l7.6-4.8a.6.6 0 0 0 0-1L5.9 2.7a.6.6 0 0 0-.9.5Z" />
          </svg>
        )}
      </button>
      <div className="min-w-0 flex-1">
        <MiddleCut text={file.name === VOICE_FILE ? "Voice message" : file.name} className="text-[14px] font-semibold" />
        <div className="my-1 h-1 rounded-sm bg-line">
          <div className="h-full rounded-sm bg-blue" style={{ width: `${fraction * 100}%` }} />
        </div>
        <div className="text-[12px] text-ink-soft tabular-nums">{mine && state.fetching ? "Getting it ready…" : time}</div>
      </div>
      <button
        type="button"
        title="How fast sounds play"
        onClick={() => player.nextSpeed()}
        className="min-w-9 shrink-0 cursor-pointer rounded-md px-1.5 py-1 text-[12px] font-semibold text-ink-soft hover:bg-blue-tint"
      >
        {state.speed < 1.25 ? "1×" : state.speed < 1.75 ? "1.5×" : "2×"}
      </button>
      <a href={src} download={file.name} title="Download" aria-label="Download" className="flex size-8 shrink-0 items-center justify-center rounded-md text-ink-soft hover:bg-blue-tint">
        <DownloadMark />
      </a>
    </div>
  );
}

/** A link's preview: a picture alone if the link is straight to one, or
 * else the site, the title, some of what it says, and its picture. */
export function Previews({ previews, workspaceId }: { previews: LinkPreview[]; workspaceId: string }) {
  const [open, setOpen] = useState<ImageInfo | undefined>();
  if (!previews.length) return null;
  return (
    <div className="flex flex-col gap-2 pt-1.5">
      {previews.map((preview) => {
        const media = !!preview.image && !preview.site && !preview.title && !preview.description;
        if (media && preview.image) {
          const [width, height] = fitted(preview.image.width, preview.image.height, SINGLE_IMAGE[0], SINGLE_IMAGE[1]);
          const image = preview.image;
          return (
            <button key={preview.url} type="button" onClick={() => setOpen(image)} aria-label="Full size" className="block w-fit cursor-zoom-in overflow-hidden rounded-lg border border-line" style={{ width, height }}>
              <img src={imagePath(workspaceId, image.id)} alt="" loading="lazy" className="size-full object-cover" />
            </button>
          );
        }
        const picture = preview.image && fitted(preview.image.width, preview.image.height, 360, 200);
        return (
          <a
            key={preview.url}
            href={preview.url}
            target="_blank"
            rel="noopener noreferrer nofollow"
            className="block max-w-[520px] border-l-4 border-line pl-3 text-ink no-underline"
          >
            {preview.site && <span className="block text-[12px] font-semibold text-ink-soft">{preview.site}</span>}
            {preview.title && <span className="block text-[14px] font-semibold text-blue hover:underline">{preview.title}</span>}
            {preview.description && <span className="line-clamp-3 block text-[14px] text-ink-soft">{preview.description}</span>}
            {preview.image && picture && (
              <img
                src={imagePath(workspaceId, preview.image.id)}
                alt=""
                loading="lazy"
                width={picture[0]}
                height={picture[1]}
                className="mt-1.5 rounded-md border border-line object-cover"
                style={{ width: picture[0], height: picture[1] }}
              />
            )}
          </a>
        );
      })}
      {open && <ImageViewer images={[open]} start={0} workspaceId={workspaceId} close={() => setOpen(undefined)} />}
    </div>
  );
}

/** An agent's work on a message so far, as the app shows it: what it's
 * doing, its steps (folded), a question waiting for its owner, and how it
 * ended. Stopping it and answering are on the computer that runs it. */
export function WorkView({ message, work, agentName, ownerName }: { message: Message; work: Work; agentName: string; ownerName: string }) {
  const [expanded, setExpanded] = useState(false);
  const steps = work.steps ?? [];
  const doing =
    [...steps].reverse().find((step) => step.status === "running")?.title ?? (message.body ? "Writing…" : "Thinking…");
  const ending =
    work.state === "failed"
      ? { text: work.note ?? "Something went wrong.", danger: true }
      : work.state === "stopped"
        ? { text: work.note ? `Stopped. ${work.note}` : "Stopped.", danger: false }
        : work.state === "done" && work.note
          ? { text: work.note, danger: false }
          : work.state === "done" && !message.body && !steps.length
            ? { text: "It had nothing to say.", danger: false }
            : undefined;
  return (
    <div className="flex flex-col gap-1 pt-0.5 text-[13px]">
      {work.state === "working" && (
        <div className="flex items-center gap-2 text-ink-soft">
          <span className="size-2 shrink-0 animate-pulse rounded-full bg-blue" />
          <span className="min-w-0 truncate">{doing}</span>
        </div>
      )}
      {steps.length > 0 && (
        <button type="button" onClick={() => setExpanded(!expanded)} className="flex w-fit cursor-pointer items-center gap-1 text-ink-soft hover:text-ink">
          <span>{expanded ? "▾" : "▸"}</span>
          {steps.length} step{steps.length === 1 ? "" : "s"}
        </button>
      )}
      {expanded && (
        <ul className="flex flex-col gap-0.5 pl-3.5">
          {steps.map((step, n) => (
            <li key={n} className="flex items-start gap-1.5">
              <span className={step.status === "done" ? "text-mint" : step.status === "failed" ? "text-coral" : "text-ink-soft"}>
                {step.status === "done" ? "✓" : step.status === "failed" ? "✗" : "…"}
              </span>
              <span className="min-w-0 text-ink-soft">{step.title}</span>
            </li>
          ))}
        </ul>
      )}
      {work.asking && (
        <div className="rounded-md bg-blue-tint px-3 py-2">
          <p>
            {agentName} asks to: {work.asking}
          </p>
          <p className="text-ink-soft">Waiting for {ownerName} to answer, on the computer that runs it.</p>
        </div>
      )}
      {ending && <p className={ending.danger ? "text-coral" : "text-ink-soft"}>{ending.text}</p>}
    </div>
  );
}
