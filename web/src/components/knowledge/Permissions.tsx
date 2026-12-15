import { useState } from "react";
import { Button, Field } from "#/components/ui";
import type { Collection, Grants, Library, Permission } from "#/lib/knowledge";

type Props = {
  data: Library;
  self: string;
  scope: Collection;
  save: (name: string, grants: Grants) => void;
  cancel: () => void;
};

export function Permissions({ data, self, scope, save, cancel }: Props) {
  const creating = scope.id === "company";
  const [name, setName] = useState(creating ? "" : scope.name);
  const [grants, setGrants] = useState<Grants>(() => {
    const live = new Set(data.candidates.map((p) => p.id));
    return {
      ...Object.fromEntries(
        Object.entries(data.grants).filter(([id]) => live.has(id)),
      ),
      [self]: "manage",
    };
  });
  const [filter, setFilter] = useState("");
  function change(id: string, role: string) {
    const next = { ...grants };
    if (role) next[id] = role as Permission;
    else {
      delete next[id];
      for (const p of data.candidates)
        if (p.agent_owner === id) delete next[p.id];
    }
    setGrants(next);
  }
  const people = data.candidates.filter((p) => !p.agent_owner);
  const agents = data.candidates.filter(
    (p) => p.agent_owner && grants[p.agent_owner],
  );
  const count = people.filter((p) => grants[p.id]).length;
  return (
    <form
      className="space-y-4"
      onSubmit={(e) => {
        e.preventDefault();
        save(name, grants);
      }}
    >
      <h2 className="text-xl font-bold">
        {creating ? "New restricted collection" : "Collection access"}
      </h2>
      <p className="text-sm text-ink-soft">
        Only the people you select can see this collection, including its name
        and previous revisions. Managers can change access. Choose a second
        manager for continuity.
      </p>
      {scope.id === "support_desk" && (
        <p className="font-semibold">
          This grant also gives access to customer records in Support.
        </p>
      )}
      {scope.id === "support_billing" && (
        <p className="font-semibold">
          People and agents with both Support grants can also see payment
          amounts and events.
        </p>
      )}
      <Field
        label="Collection name"
        required
        maxLength={64}
        placeholder="Finance"
        value={name}
        onChange={(e) => setName(e.target.value)}
      />
      <div>
        <h3 className="mb-2 font-semibold">Members · {count} selected</h3>
        {people.length > 6 && (
          <Field
            label="Find a member"
            quietLabel
            placeholder="Find a member"
            value={filter}
            onChange={(e) => setFilter(e.target.value)}
          />
        )}
        <div className="max-h-72 overflow-y-auto">
          {people
            .filter((p) => p.name.toLowerCase().includes(filter.toLowerCase()))
            .map((p) => (
              <label
                key={p.id}
                className="flex items-center justify-between gap-3 border-b border-line py-2"
              >
                <span className="min-w-0 wrap-anywhere">
                  {p.name}
                  {p.id === self ? " (you)" : ""}
                </span>
                <select
                  className="rounded border border-line bg-paper p-2"
                  disabled={p.id === self}
                  value={grants[p.id] ?? ""}
                  onChange={(e) => change(p.id, e.target.value)}
                >
                  <option value="">No access</option>
                  <option value="read">Read</option>
                  <option value="edit">Edit</option>
                  <option value="manage">Manage</option>
                </select>
              </label>
            ))}
        </div>
      </div>
      <div className="rounded-lg bg-blue-tint p-3">
        <h3 className="font-semibold">
          Agent access · {agents.filter((p) => grants[p.id]).length} selected
        </h3>
        <p className="mt-1 text-sm text-ink-soft">
          Leave agents unchecked to keep this collection human-only. An approved
          agent can read it in a direct chat with its owner if the owner also
          enables Knowledge. The text can reach the agent’s model provider.
        </p>
        {agents.map((p) => (
          <label key={p.id} className="mt-3 flex items-center gap-2">
            <input
              type="checkbox"
              checked={grants[p.id] === "agent"}
              onChange={(e) => change(p.id, e.target.checked ? "agent" : "")}
            />
            <span>
              {p.name} · {people.find((o) => o.id === p.agent_owner)?.name}
            </span>
          </label>
        ))}
      </div>
      <div className="flex flex-wrap gap-4">
        <Button type="submit">
          {creating ? "Create restricted collection" : "Save access"}
        </Button>
        <Button type="button" variant="quiet" onClick={cancel}>
          Cancel
        </Button>
      </div>
    </form>
  );
}
