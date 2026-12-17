import type { ChatState } from "./chat";
import type { Message } from "./protocol";

export function reviewable(s: ChatState, source: Message) {
  const c = s.channels.find((x) => x.id === source.channel_id);
  const person = s.me && s.people[s.me];
  if (
    !person ||
    person.guest ||
    person.removed ||
    s.connection !== "open" ||
    c?.kind !== "public" ||
    c.archived ||
    c.shared_with?.length ||
    c.member_ids.length ||
    s.left.has(c.id)
  )
    return false;
  const t = s.thread;
  const messages =
    t?.loaded &&
    t.channel_id === c.id &&
    t.parent_id === (source.parent_id ?? source.id)
      ? [t.parent, ...t.replies]
      : (s.messages[c.id] ?? []);
  return messages.some(
    (m) =>
      m?.id === source.id &&
      m.body === source.body &&
      m.parent_id === source.parent_id,
  );
}

export function excerpt(
  body: string,
  selection: Selection | null,
  row: Element | null,
) {
  const box = row?.querySelector("[data-review-body]");
  if (
    !box ||
    !selection?.anchorNode ||
    !selection.focusNode ||
    !box.contains(selection.anchorNode) ||
    !box.contains(selection.focusNode)
  )
    return "";
  const text = selection.toString().trim();
  return body.includes(text) ? text : "";
}

import { client, type Full } from "./knowledge";
export type Reference = { collection: string; doc: Full };
export type Audience = { channel_id: string; agent_id: string };
const variable = /\{\{([a-zA-Z][\w-]{0,39})\}\}/g;
export const fields = (text: string) => [
  ...new Set(Array.from(text.matchAll(variable), (m) => m[1])),
];
export function expand(text: string, values: Record<string, string>) {
  return text.replace(variable, (token, name) =>
    Object.hasOwn(values, name) ? values[name].trim() || token : token,
  );
}
export function verifyVersion(original: Full, latest: Full) {
  if (
    latest.id !== original.id ||
    latest.version !== original.version ||
    latest.body !== original.body ||
    latest.archived ||
    latest.warnings.length
  )
    throw Error("Knowledge changed or needs review. Reselect the item.");
}
export async function verifyReferences(
  workspace: string,
  refs: Reference[],
  agent: Audience,
) {
  for (const { collection, doc } of refs) {
    const read = client(workspace, collection);
    for (const audience of [{}, { agent }])
      verifyVersion(doc, await read<Full>("read", { id: doc.id, ...audience }));
  }
}
export const fits = (text: string) => Array.from(text).length <= 4000;
