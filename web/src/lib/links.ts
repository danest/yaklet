export function readTarget(v: unknown) {
  if (typeof v !== "string") return;
  const m = /^([\w-]{1,128})\.([1-9]\d{0,15})(?:\.([1-9]\d{0,15}))?$/.exec(v);
  if (
    !m ||
    !Number.isSafeInteger(+m[2]) ||
    (m[3] && (!Number.isSafeInteger(+m[3]) || +m[3] >= +m[2]))
  )
    return;
  return { channel_id: m[1], id: +m[2], parent_id: m[3] ? +m[3] : undefined };
}
export function messagePath(
  workspace: string,
  m: { channel_id: string; id: number; parent_id?: number },
) {
  return (
    "/w/" +
    encodeURIComponent(workspace) +
    "?at=" +
    [m.channel_id, m.id, m.parent_id].filter(Boolean).join(".")
  );
}
export function safeReturn(path: unknown) {
  if (
    typeof path !== "string" ||
    !/^\/w\/[\w-]+\?at=[\w.-]+$/.test(path) ||
    !readTarget(path.split("=")[1])
  )
    return "/";
  return path;
}
