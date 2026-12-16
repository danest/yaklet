import { useEffect, useRef, useState } from "react";
import type { Message } from "#/lib/protocol";
import { client } from "#/lib/knowledge";
import type { Draft, Library } from "#/lib/knowledge";
import { Editor } from "./Documents";
import { Button, Problem } from "#/components/ui";

// The draft stays in this dialog. No message text in URLs, storage or the library
// until someone checks the text and explicitly publishes it.
export default function ThreadCapture({
  workspace,
  channel,
  messages,
  close,
  saved,
}: {
  workspace: string;
  channel: string;
  messages: Message[];
  close: () => void;
  saved: () => void;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [library, setLibrary] = useState<Library>();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [seed] = useState(() => ({
    body: messages
      .filter((m) => m.body)
      .map((m) => `**${m.author}**\n\n${m.body}`)
      .join("\n\n"),
    note: `From #${channel} · thread ${messages[0].id}`,
  }));
  useEffect(() => {
    const el = dialog.current!;
    el.showModal();
    let live = true;
    client(
      workspace,
      "company",
    )<Library>("list")
      .then((d) => {
        if (live) setLibrary(d);
      })
      .catch((e) => {
        if (live) setError(e.message);
      });
    return () => {
      live = false;
      el.close();
    };
  }, [workspace]);
  async function save(draft: Draft) {
    setBusy(true);
    try {
      await client(workspace, "company")("save", { draft });
      saved();
    } catch (e) {
      setError((e as Error).message);
      setBusy(false);
    }
  }
  return (
    <dialog
      data-desk
      ref={dialog}
      aria-label="Save thread to Knowledge"
      className="m-auto max-h-[90dvh] w-[min(680px,95vw)] overflow-y-auto rounded-xl bg-paper p-5 text-ink backdrop:bg-black/30"
      onKeyDown={(e) => {
        if (e.key === "Escape") e.stopPropagation();
      }}
      onCancel={(e) => {
        e.preventDefault();
        if (!busy) close();
      }}
    >
      <fieldset disabled={busy}>
        <Problem>{error}</Problem>
        {library ? (
          <Editor
            scope={library.collections[0]}
            seed={seed}
            docs={library.documents}
            cancel={close}
            save={save}
          />
        ) : (
          <Button variant="quiet" onClick={close}>
            Cancel
          </Button>
        )}
      </fieldset>
    </dialog>
  );
}
