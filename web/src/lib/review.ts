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

export function candidates(s: ChatState, source: Message) {
  const t = s.thread;
  if (
    !t?.loaded ||
    !t.parent ||
    t.channel_id !== source.channel_id ||
    t.parent_id !== (source.parent_id ?? source.id)
  )
    return [source];
  return [t.parent, ...t.replies].filter(
    (m) =>
      m.channel_id === source.channel_id &&
      (m.parent_id ?? m.id) === t.parent_id &&
      m.body.trim(),
  );
}
export function evidence(
  messages: Message[],
  people: ChatState["people"],
  reference?: Reference,
) {
  const lines = messages.map(
    (m, i) =>
      "[" +
      (i + 1) +
      "] " +
      (people[m.author_id]?.name ?? "Member") +
      ": " +
      m.body,
  );
  if (reference)
    lines.push(
      "Document: " +
        reference.doc.path +
        " v" +
        reference.doc.version +
        "\n" +
        reference.doc.body,
    );
  return lines.join("\n");
}

export const handoff =
  "HANDOFF: Summarize only the numbered messages. Cover confirmed facts and decisions, open questions, and next actions with owners. Cite each claim with [n]. Never guess an owner or decision.";
export function citations(answer: string, sources: Message[]) {
  const numbers = [
    ...new Set(Array.from(answer.matchAll(/\[(\d+)\]/g), (m) => Number(m[1]))),
  ];
  return {
    numbers: numbers.filter((n) => n >= 1 && n <= sources.length),
    invalid:
      !numbers.length || numbers.some((n) => n < 1 || n > sources.length),
  };
}
export function assignment(
  mode: "Ask" | "Compare" | "Summarize",
  i: number,
  instruction: string,
) {
  if (mode === "Summarize") return handoff;
  const role =
    mode === "Compare"
      ? "Begin with Supported, Disputed or Unclear for the claim. Give independent evidence and a next step. Cite numbered messages with [n] when available."
      : [
          "Check the evidence and propose a next step.",
          "Independently challenge the claim and flag any unsupported conclusion.",
          "Draft a customer-facing answer without internal details.",
        ][i];
  return role + (instruction ? " Team request: " + instruction : "");
}

// Notes are private to a browser profile. No account or channel fallbacks.
export function memoryScope(
  workspace: string,
  user: string,
  channel: string,
  agent: string,
) {
  return (
    "yaklet.review.note." + JSON.stringify([workspace, user, channel, agent])
  );
}
export function readMemory(key: string) {
  try {
    return localStorage.getItem(key) ?? "";
  } catch {
    return "";
  }
}
export function saveMemory(key: string, text: string) {
  if (text) localStorage.setItem(key, text);
  else localStorage.removeItem(key);
}

export function savedTeam(key: string, eligible: string[]) {
  try {
    const saved: unknown = JSON.parse(readMemory(key));
    if (
      Array.isArray(saved) &&
      saved.length >= 2 &&
      saved.length <= 3 &&
      new Set(saved).size === saved.length &&
      saved.every((id) => eligible.includes(id))
    )
      return saved as string[];
  } catch {
    /* Missing and unreadable preferences both start empty. */
  }
  return [];
}
export function differentAssessments(answers: string[]) {
  const labels = answers
    .map((a) =>
      a
        .trim()
        .match(/^(supported|disputed|unclear)\b/i)?.[1]
        .toLowerCase(),
    )
    .filter(Boolean);
  return new Set(labels).size > 1;
}
