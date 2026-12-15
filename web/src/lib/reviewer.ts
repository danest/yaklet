import type { Full } from "./knowledge";
import type { Message } from "./protocol";

export type Watch = { phrase: string; doc: string };
export function matchClaim(messages: Message[], phrase: string) {
  const normalize = (s: string) =>
    s
      .normalize("NFKC")
      .toLowerCase()
      .replace(/[^\p{L}\p{N}]+/gu, " ")
      .trim();
  const target = normalize(phrase);
  if (target.length < 4) return;
  return messages
    .filter((m) => !m.work || m.work.state === "done")
    .reverse()
    .find((m) =>
      (" " + normalize(m.body ?? "") + " ").includes(" " + target + " "),
    );
}
export function guidance(doc: Full) {
  if (doc.archived || doc.warnings.length) return;
  const text = doc.body
    .split(/\n\s*\n/)
    .map((p) => p.trim())
    .find((p) => p && !p.startsWith("#"));
  return text && text.length <= 600 ? text : undefined;
}

export function nextClaim(
  replies: Message[],
  after: number,
  phrase: string,
  agent: string,
) {
  return matchClaim(
    replies
      .filter(
        (m) =>
          m.id > after &&
          m.author_id !== agent &&
          !m.edited_at_ms &&
          !m.images?.length &&
          !m.files?.length &&
          m.body?.length <= 1200,
      )
      .reverse(),
    phrase,
  );
}
