// Getting files ready to send, as the desktop app does (crates/app/src/
// images.rs and files.rs): an image is told by its first bytes, not its
// name, and sent as it is if it's a PNG, JPEG, GIF or WebP, converted to a
// PNG if it's a BMP, icon or TIFF, or to a JPEG if it's a HEIC or AVIF
// photo, when this browser can read it; anything else goes as a file.
import type { FileInfo, ImageInfo } from "#/lib/protocol";

/** The largest image and file the server takes (MAX_IMAGE_BYTES, MAX_FILE_BYTES). */
export const MAX_IMAGE_BYTES = 25 * 1024 * 1024;
export const MAX_FILE_BYTES = 100 * 1024 * 1024;
/** The most of each a message can have (MAX_IMAGES_PER_MESSAGE, MAX_FILES_PER_MESSAGE). */
export const MAX_IMAGES_PER_MESSAGE = 10;
export const MAX_FILES_PER_MESSAGE = 10;

/** What a file turned out to be, ready to upload. */
export type Prepared =
  | { kind: "image"; name: string; blob: Blob; contentType: string; width: number; height: number }
  | { kind: "file"; name: string; blob: Blob; contentType: string };

type Sniffed = { shared: string } | { lossless: true } | { photo: true } | undefined;

/** What an image is, from its first bytes. */
function sniff(head: Uint8Array): Sniffed {
  const at = (offset: number, ...bytes: number[]) => bytes.every((b, i) => head[offset + i] === b);
  const ascii = (offset: number, text: string) => [...text].every((c, i) => head[offset + i] === c.charCodeAt(0));
  // HEIC and AVIF are both in an ISO media file: "ftyp" and a brand.
  if (ascii(4, "ftyp")) {
    const brand = String.fromCharCode(...head.slice(8, 12));
    return ["heic", "heix", "hevc", "hevx", "heim", "heis", "mif1", "msf1", "avif"].includes(brand) ? { photo: true } : undefined;
  }
  if (at(0, 0x89, 0x50, 0x4e, 0x47)) return { shared: "image/png" };
  if (at(0, 0xff, 0xd8, 0xff)) return { shared: "image/jpeg" };
  if (ascii(0, "GIF8")) return { shared: "image/gif" };
  if (ascii(0, "RIFF") && ascii(8, "WEBP")) return { shared: "image/webp" };
  if (ascii(0, "BM")) return { lossless: true };
  if (at(0, 0, 0, 1, 0)) return { lossless: true };
  if (at(0, 0x49, 0x49, 0x2a, 0) || at(0, 0x4d, 0x4d, 0, 0x2a)) return { lossless: true };
  return undefined;
}

function extension(name: string): string {
  const dot = name.lastIndexOf(".");
  return dot > 0 ? name.slice(dot + 1).toLowerCase() : "";
}

function renamed(name: string, to: string): string {
  const dot = name.lastIndexOf(".");
  return `${dot > 0 ? name.slice(0, dot) : name}.${to}`;
}

/** What to tell the server a file is, from its name (files::content_type). */
export function contentTypeOf(name: string): string {
  const types: Record<string, string> = {
    pdf: "application/pdf",
    doc: "application/msword",
    docx: "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
    xls: "application/vnd.ms-excel",
    xlsx: "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
    ppt: "application/vnd.ms-powerpoint",
    pptx: "application/vnd.openxmlformats-officedocument.presentationml.presentation",
    pages: "application/vnd.apple.pages",
    numbers: "application/vnd.apple.numbers",
    key: "application/vnd.apple.keynote",
    odt: "application/vnd.oasis.opendocument.text",
    ods: "application/vnd.oasis.opendocument.spreadsheet",
    rtf: "application/rtf",
    txt: "text/plain",
    md: "text/markdown",
    csv: "text/csv",
    json: "application/json",
    xml: "application/xml",
    html: "text/html",
    htm: "text/html",
    ics: "text/calendar",
    vcf: "text/vcard",
    eml: "message/rfc822",
    zip: "application/zip",
    gz: "application/gzip",
    svg: "image/svg+xml",
    mp3: "audio/mpeg",
    m4a: "audio/mp4",
    wav: "audio/wav",
    webm: "video/webm",
    mp4: "video/mp4",
    mov: "video/quicktime",
  };
  return types[extension(name)] ?? "application/octet-stream";
}

/** The kind of file, as its card says it: "PDF", "Word document", or its
 * extension (files::kind). */
export function fileKind(name: string): string {
  const ext = extension(name);
  const known: Record<string, string> = {
    pdf: "PDF",
    doc: "Word document",
    docx: "Word document",
    xls: "Excel spreadsheet",
    xlsx: "Excel spreadsheet",
    ppt: "PowerPoint",
    pptx: "PowerPoint",
    pages: "Pages document",
    numbers: "Numbers spreadsheet",
    key: "Keynote",
    csv: "CSV",
    txt: "Text",
    md: "Text",
    rtf: "Text",
    zip: "Archive",
    gz: "Archive",
    mp3: "Audio",
    m4a: "Audio",
    wav: "Audio",
    webm: "Video",
    mp4: "Video",
    mov: "Video",
  };
  if (!ext) return "File";
  return known[ext] ?? ext.toUpperCase();
}

/** A file's badge, "PDF" and the like, and its colours: documents blue,
 * spreadsheets green, slides orange, PDFs red (files::badge). */
export function fileBadge(name: string): { label: string; strong: string; pale: string } {
  const ext = extension(name);
  const tint =
    ext === "pdf"
      ? ["#c03a32", "#fbe4e2"]
      : ["doc", "docx", "pages", "odt", "rtf", "txt", "md"].includes(ext)
        ? ["#1f5fbf", "#e4eefc"]
        : ["xls", "xlsx", "numbers", "ods", "csv"].includes(ext)
          ? ["#2e8540", "#e1f3e5"]
          : ["ppt", "pptx", "key"].includes(ext)
            ? ["#c75a1c", "#fce9dd"]
            : ["#4a5872", "#e8ecf2"];
  return { label: ext.slice(0, 4).toUpperCase() || "FILE", strong: tint[0], pale: tint[1] };
}

export function humanSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${Math.round(bytes / 1024)} KB`;
  if (bytes < 1024 * 1024 * 1024) return `${(bytes / 1024 / 1024).toFixed(1).replace(/\.0$/, "")} MB`;
  return `${(bytes / 1024 / 1024 / 1024).toFixed(1).replace(/\.0$/, "")} GB`;
}

/** An image decoded the right way up: an image element applies a photo's
 * rotation (its EXIF orientation) in every current browser, so its natural
 * size is the size it's shown, as the app's `measure` works out. */
export async function loadImage(blob: Blob): Promise<HTMLImageElement | undefined> {
  const url = URL.createObjectURL(blob);
  try {
    const image = new Image();
    image.src = url;
    await image.decode();
    return image.naturalWidth > 0 && image.naturalHeight > 0 ? image : undefined;
  } catch {
    return undefined;
  } finally {
    URL.revokeObjectURL(url);
  }
}

/** Draws an image anew, the right way up, as a PNG or JPEG. */
async function redraw(blob: Blob, type: "image/png" | "image/jpeg"): Promise<{ blob: Blob; width: number; height: number } | undefined> {
  const image = await loadImage(blob);
  if (!image) return undefined;
  const canvas = document.createElement("canvas");
  canvas.width = image.naturalWidth;
  canvas.height = image.naturalHeight;
  const context = canvas.getContext("2d");
  if (!context) return undefined;
  context.drawImage(image, 0, 0);
  const out = await new Promise<Blob | null>((done) => canvas.toBlob(done, type, 0.85));
  return out ? { blob: out, width: canvas.width, height: canvas.height } : undefined;
}

/** Width and height, the right way up. */
async function measure(blob: Blob): Promise<{ width: number; height: number } | undefined> {
  const image = await loadImage(blob);
  return image && { width: image.naturalWidth, height: image.naturalHeight };
}

/** Gets a file ready to send: as an image, if it is one this browser can
 * read, or else as a file. Throws what's wrong with it, to show. */
export async function prepare(file: File): Promise<Prepared> {
  const name = file.name || "Pasted image.png";
  if (file.size === 0) throw new Error(`${name} is empty.`);
  const head = new Uint8Array(await file.slice(0, 64).arrayBuffer());
  const kind = sniff(head);
  // Camera raw photos and many scans start like a TIFF but are kept as
  // they are: only a .tif or .tiff counts.
  const tiff = (head[0] === 0x49 && head[1] === 0x49) || (head[0] === 0x4d && head[1] === 0x4d);
  const image = kind && (!tiff || ["tif", "tiff"].includes(extension(name)));
  if (image) {
    let ready: Prepared | undefined;
    if ("shared" in kind) {
      const size = await measure(file);
      if (size) ready = { kind: "image", name, blob: file, contentType: kind.shared, ...size };
    } else {
      const type = "photo" in kind ? "image/jpeg" : "image/png";
      const drawn = await redraw(file, type);
      if (drawn) ready = { kind: "image", name: renamed(name, type === "image/jpeg" ? "jpg" : "png"), blob: drawn.blob, contentType: type, width: drawn.width, height: drawn.height };
    }
    // Too big to show, it goes as a file, as it is, as the app sends it.
    if (ready && ready.blob.size <= MAX_IMAGE_BYTES) return ready;
    // Not one this browser reads either: a file, as it is.
  }
  if (file.size > MAX_FILE_BYTES) throw new Error(`${name} is too big to send: files can be up to ${humanSize(MAX_FILE_BYTES)}.`);
  return { kind: "file", name, blob: file, contentType: contentTypeOf(name) };
}

/** Uploads something prepared to a channel, saying how far it's got.
 * Resolves with what the server made of it; `cancel` stops it. */
export function upload(
  workspaceId: string,
  channelId: string,
  prepared: Prepared,
  progress: (fraction: number) => void,
): { done: Promise<ImageInfo | FileInfo>; cancel: () => void } {
  const query = new URLSearchParams({ channel_id: channelId, name: prepared.name });
  if (prepared.kind === "image") {
    query.set("width", String(prepared.width));
    query.set("height", String(prepared.height));
  }
  const route = prepared.kind === "image" ? "images" : "files";
  const request = new XMLHttpRequest();
  const done = new Promise<ImageInfo | FileInfo>((resolve, reject) => {
    request.open("POST", `/api/workspaces/${encodeURIComponent(workspaceId)}/${route}?${query}`);
    request.setRequestHeader("Content-Type", prepared.contentType);
    request.upload.onprogress = (event) => event.lengthComputable && progress(event.loaded / event.total);
    request.onload = () => {
      let data: unknown = null;
      try {
        data = JSON.parse(request.responseText);
      } catch {
        data = null;
      }
      if (request.status >= 200 && request.status < 300 && data) resolve(data as ImageInfo | FileInfo);
      else reject(new Error((data as { error?: string } | null)?.error ?? `Something went wrong (${request.status}).`));
    };
    request.onerror = () => reject(new Error("The upload stopped. Check your connection."));
    request.onabort = () => reject(new Error("cancelled"));
    request.send(prepared.blob);
  });
  return { done, cancel: () => request.abort() };
}
