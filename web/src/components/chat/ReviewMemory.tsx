import { useState } from "react";
import { Button, Problem } from "../ui";
import { readMemory, saveMemory } from "#/lib/review";

export function ReviewMemory({
  scope,
  agent,
  channel,
  value,
  include,
}: {
  scope: string;
  agent: string;
  channel: string;
  value: string;
  include: (s: string) => void;
}) {
  const [text, edit] = useState(() => readMemory(scope));
  const [notice, set] = useState("");
  const [error, warn] = useState("");
  function save(body: string) {
    try {
      saveMemory(scope, body);
      edit(body);
      include("");
      warn("");
      set(body ? "Saved on this device." : "Forgotten on this device.");
    } catch {
      set("");
      warn("Device storage unavailable. No changes saved.");
    }
  }
  return (
    <details className="space-y-2">
      <summary className="cursor-pointer font-semibold text-blue">
        Agent memory{value ? " · included" : ""}
      </summary>
      <p className="text-xs text-ink-soft">
        For you and {agent} in #{channel}, stored in this browser profile. Avoid
        secrets and customer data. Forgetting a note keeps earlier DMs intact.
      </p>
      <textarea
        aria-label="Memory note"
        placeholder="Keep replies brief and use plain language."
        maxLength={600}
        className="w-full rounded-md bg-ground p-2"
        value={text}
        onChange={(e) => {
          edit(e.target.value);
          include("");
          set("");
          warn("");
        }}
      />
      <div className="flex flex-wrap items-center gap-2">
        <Button
          variant="plain"
          disabled={!text.trim()}
          onClick={() => save(text.trim())}
        >
          Save note
        </Button>
        <Button variant="quiet" onClick={() => save("")}>
          Forget
        </Button>
        <label className="flex items-center gap-2">
          <input
            type="checkbox"
            className="accent-blue"
            disabled={!text.trim()}
            checked={!!value}
            onChange={(e) => include(e.target.checked ? text.trim() : "")}
          />
          Include this time
        </label>
      </div>
      {notice && (
        <p role="status" className="text-xs text-ink-soft">
          {notice}
        </p>
      )}
      {error && <Problem>{error}</Problem>}
    </details>
  );
}
