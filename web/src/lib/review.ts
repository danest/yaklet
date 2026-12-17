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
export const modes = ["Ask", "Summarize", "Compare", "Draft"] as const;
export type ReviewMode = (typeof modes)[number];
export function assignment(mode: ReviewMode, i: number, instruction: string) {
  if (mode === "Summarize") return handoff;
  if (mode === "Draft")
    return (
      (instruction ? "Team guidance: " + instruction + " " : "") +
      "Write only a short reply addressed directly to the customer. Acknowledge their concern, explain verified facts in plain language and ask for clarification if needed. Omit internal IDs, citations, tools, private notes and instructions to staff. Describe what you can verify without making policy decisions. Never invent actions taken, promise a refund, deny a refund or request sensitive information."
    );
  const role =
    mode === "Compare"
      ? 'For the last proposed action in the question, put exactly one decision on the first line: "Decision: Proceed" to do it now, "Decision: Wait" to check first, "Decision: Decline" to rule it out, or "Decision: Unknown" if there is no clear proposal or recommendation. On the next line explain your reasoning and next step. Cite numbered evidence with [n] when available.'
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
// Compare an explicit decision about the shared proposal, never the agent's
// confidence or labels in quoted evidence. No extra model call or DM sharing.
export function decision(text: string) {
  const lines = text.trim().replaceAll("**", "").split(/\r?\n/);
  if (lines.slice(1).some((line) => /^\s*Decision:/i.test(line))) return;
  const first = lines[0].trim();
  const choice = first
    .match(/^Decision:\s*(proceed|wait|decline|unknown)\.?$/i)?.[1]
    .toLowerCase();
  if (choice === "unknown") return;
  return choice;
}
export function compareDecisions(answers: string[]) {
  if (answers.length < 2 || answers.some((a) => !a.trim())) return;
  const decisions = answers.map(decision);
  const known = new Set(decisions.filter(Boolean));
  if (known.size > 1)
    return "Agents recommend different actions. Check their reasoning before deciding.";
  if (decisions.includes(undefined))
    return "No clear comparison. Review the individual answers.";
  const who = answers.length === 2 ? "Both agents" : "All three agents";
  switch (decisions[0]) {
    case "proceed":
      return who + " recommend proceeding now.";
    case "wait":
      return who + " recommend waiting before acting.";
    case "decline":
      return who + " recommend against the proposed action.";
  }
}

// A comparison team belongs to a channel. Personal single-agent defaults
// follow the user across the workspace, independently for each workflow.
export function reviewerSelection(
  workspace: string,
  user: string,
  channel: string,
  mode: ReviewMode,
  eligible: string[],
) {
  const key =
    mode === "Compare"
      ? "yaklet.review.team." + JSON.stringify([workspace, user, channel])
      : "yaklet.review.default." + JSON.stringify([workspace, user, mode]);
  const stored = readMemory(key);
  const saved =
    mode === "Compare"
      ? savedTeam(key, eligible)
      : eligible.includes(stored)
        ? [stored]
        : [];
  // Never silently substitute the only online agent for an unavailable choice.
  const chosen =
    !stored && mode !== "Compare" && eligible.length === 1
      ? [eligible[0]]
      : saved;
  return { key, saved, chosen, unavailable: !!stored && !saved.length };
}
