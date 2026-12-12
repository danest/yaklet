import type { ChatState } from "#/lib/chat";
import { mentionSuggestions } from "#/lib/emoji";
import type { Channel } from "#/lib/protocol";

/** What the search box offers above the messages it finds, as Slack's
 * does: someone to message, new or not, or a channel to open. */
export type Shortcut = { kind: "person"; id: string } | { kind: "channel"; id: string };

/** Most people, and most channels, offered above a search's messages. */
const MOST_SHORTCUTS = 5;

/** People and channels whose names fit what's typed, as the app finds them
 * (find_shortcuts): people as an @mention does, those you could message
 * (not someone else's agent); then channels whose name, or a word of it,
 * starts with it, those it starts first, archived ones aside. Up to five of
 * each, and none while the search is narrowed with in:, from: or a phrase. */
export function findShortcuts(typed: string, state: ChatState): Shortcut[] {
  const text = typed.trim();
  if (!text || text.includes(":") || text.includes('"')) return [];
  const people = Object.values(state.people)
    .filter((p) => p.user_id !== state.me && !p.removed && !p.external)
    .filter((p) => !p.agent || (state.agentsOn && p.agent.owner_id === state.me))
    .map((p) => ({ id: p.user_id, name: p.name }));
  const found: Shortcut[] = mentionSuggestions(text.replace(/^@/, ""), people)
    .slice(0, MOST_SHORTCUTS)
    .map((p) => ({ kind: "person", id: p.id }));
  const wanted = text.replace(/^#+/, "").toLowerCase().replaceAll(" ", "-");
  if (!wanted) return found;
  const fitting: { first: boolean; channel: Channel }[] = [];
  for (const channel of state.channels) {
    if (channel.kind === "direct" || channel.archived) continue;
    if (channel.name.startsWith(wanted)) fitting.push({ first: true, channel });
    else if (channel.name.split("-").slice(1).some((word) => word.startsWith(wanted))) fitting.push({ first: false, channel });
  }
  fitting.sort((a, b) => Number(b.first) - Number(a.first) || (a.channel.name < b.channel.name ? -1 : a.channel.name > b.channel.name ? 1 : 0));
  return [...found, ...fitting.slice(0, MOST_SHORTCUTS).map(({ channel }) => ({ kind: "channel" as const, id: channel.id }))];
}

/** Your direct message with just `userId`, if there is one. */
export function directWith(state: ChatState, userId: string): Channel | undefined {
  return state.channels.find(
    (c) => c.kind === "direct" && !c.group && c.member_ids.includes(userId) && c.member_ids.every((id) => id === userId || id === state.me),
  );
}
