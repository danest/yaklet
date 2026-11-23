import { useRouter } from "@tanstack/react-router";
import { useState } from "react";
import { Card, Problem } from "#/components/ui";
import { SOMETHING_WRONG } from "#/lib/messages";
import type { AiSettings } from "#/lib/types";
import { setAi } from "#/server/yaklet";

/**
 * AI in a workspace: owners and admins turn it all off at once, or each
 * part; everyone else sees what's on. Whoever runs the server can turn it
 * off for every workspace, and then nothing here turns it on.
 */
export function AiCard({
  workspaceId,
  ai,
  manager,
}: {
  workspaceId: string;
  ai: AiSettings;
  manager: boolean;
}) {
  const router = useRouter();
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState("");
  const agents = ai.features.agents !== false;
  const voice = ai.features.voice !== false;

  async function change(set: { agents?: boolean; voice?: boolean }) {
    setBusy(true);
    setProblem("");
    try {
      const result = await setAi({ data: { workspaceId, ...set } });
      if (!result.ok) return setProblem(result.error);
      await router.invalidate();
    } catch {
      setProblem(SOMETHING_WRONG);
    } finally {
      setBusy(false);
    }
  }

  const state =
    agents && voice
      ? "On: agents, and talking instead of typing."
      : agents
        ? "Agents are on; talking instead of typing is off."
        : voice
          ? "Agents are off; talking instead of typing is on."
          : "Off: no agents, and no talking instead of typing.";

  return (
    <Card>
      <h2 className="text-[15px] font-semibold">AI</h2>
      {ai.server_off ? (
        <p className="mt-0.5 text-sm text-ink-soft">
          Whoever runs this server has turned AI off for every workspace on it:
          no agents, and no talking instead of typing.
        </p>
      ) : !manager ? (
        <p className="mt-0.5 text-sm text-ink-soft" data-ai-state>
          {state}
        </p>
      ) : (
        <fieldset className="mt-2 space-y-1 text-sm" disabled={busy}>
          <legend className="sr-only">AI features</legend>
          <Switch
            checked={agents || voice}
            onChange={() =>
              void change({
                agents: !(agents || voice),
                voice: !(agents || voice),
              })
            }
            title="AI features"
            text="Everything below. Off, nobody here sees or uses AI."
          />
          <div className="space-y-1 pl-6">
            <Switch
              checked={agents}
              onChange={() => void change({ agents: !agents })}
              title="Agents"
              text="Agents people add, and what they use: models, web search, their tools and the vault."
            />
            <Switch
              checked={voice}
              onChange={() => void change({ voice: !voice })}
              title="Talking instead of typing"
              text="In the desktop app, where Whisper writes down what’s said on each computer, with its voice messages."
            />
          </div>
          {!agents && (
            <p className="pt-1 text-[13px] text-ink-soft">
              With agents off, what they use is out of sight: TinyFish, models
              and other keys stay as they were set up, for when they’re back.
            </p>
          )}
        </fieldset>
      )}
      <Problem>{problem}</Problem>
    </Card>
  );
}

function Switch({
  checked,
  onChange,
  title,
  text,
}: {
  checked: boolean;
  onChange: () => void;
  title: string;
  text: string;
}) {
  return (
    <label className="flex cursor-pointer items-start gap-2.5 rounded-lg px-1 py-1 hover:bg-blue-tint">
      <input
        type="checkbox"
        className="mt-1"
        checked={checked}
        onChange={onChange}
      />
      <span>
        <span className="block font-semibold">{title}</span>
        <span className="block text-ink-soft">{text}</span>
      </span>
    </label>
  );
}
