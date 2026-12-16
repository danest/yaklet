import { MAX_FILE_BYTES } from "./uploads";

export function clipType(supported: (type: string) => boolean) {
  return ["video/webm", "video/mp4"].find(supported);
}
export function clipFile(chunks: Blob[], mime: string) {
  const type = mime.split(";")[0];
  if (!["video/mp4", "video/webm"].includes(type))
    throw Error("This recording format is unsupported.");
  const f = new File(chunks, "clip-" + Date.now() + "." + type.split("/")[1], {
    type,
  });
  if (!f.size || f.size > MAX_FILE_BYTES)
    throw Error("Choose a shorter clip or try recording again.");
  return f;
}
