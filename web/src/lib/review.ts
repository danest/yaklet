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
