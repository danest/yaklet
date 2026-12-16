# Workspace knowledge

Open **Knowledge** on desktop or **Workspace tools → Knowledge** in web chat. One workspace holds one
company library with optional restricted collections. Use a path such as
`support/refunds.md` or `engineering/runbooks/failed-deploy.md` to organize
Markdown documents. Search is scoped to the selected collection.

## Where to store information

**Company** is visible and editable by every full workspace member. Only
owners and admins can create restricted collections and approve or reject
agents' changes to Company. Guests cannot open Knowledge.

For example, a finance lead could keep payment approval procedures in
**Finance** and a general expense FAQ in **Company**. To set that up, an
owner or admin selects **Company → + Restricted collection**, enters
**Finance**, and gives access to the people who need it. Start there
before saving any sensitive text. Folders organize documents within a
collection and all folders share its access list.

| Collection permission | What it allows |
| --- | --- |
| None | No discovery, search results, documents or history |
| Read | Read and search the collection and its previous revisions |
| Edit | Read, create, edit, review, archive and restore |
| Manage | Edit and change the collection name and access list |

The creator starts as a manager. Add a second manager for continuity.
Workspace owners and admins have no automatic access to restricted
collections. If all the managers leave, there is no in-app recovery
mechanism. A manager can grant a named agent read access only if its
owner also has access. Removing the owner's access disables that agent's
access. **Manage access** changes permissions for all revisions.

**Use sample data in development.** The local server has test identities
and a shared development inbox. Keep card numbers, security codes,
credentials and raw payment records out of Knowledge. Store procedures
and references to records in the company's payment system. Text and
revision history live in workspace SQLite. Archive preserves history.
Removing access prevents new reads. It cannot erase content someone
already downloaded, copied, sent in chat or supplied to a model.

## Writing, reviewing and restoring

1. Choose the collection and **New document**. Write Markdown, describe
   the change and set the review interval in days. On the web you can
   import Markdown or plain text, preview it and download a revision.
2. Select up to eight source documents in this collection. For example,
   the onboarding checklist might depend on the expense policy.
3. Save. Each revision records its author, time, change note and source
   versions. History survives a path change. On the web, **History →
   Compare** highlights text changes and **Copy revision link** points at
   one version. Readers must still have access when they open the link.
4. If someone else saved first, Yaklet refuses to overwrite their change.
   The web editor lets you see the latest text and keep your draft while
   you reconcile the two. Restoring an old revision makes a new one.

In an internal public thread on the web, **⋯ → Save to Knowledge** opens a
draft with its text and a note identifying the thread. Edit it before
saving to Company. This option is unavailable for direct messages,
private channels and channels with guests or other organizations.
Attachments are not copied. Later chat edits do not change the document.

## When a document needs review

The server computes warnings when reading or searching. The **Needs
review** filter lists active documents with warnings. A warning appears
when the review interval has elapsed, a tracked source has changed or
been archived, or a source itself needs review. Warnings follow chains
of dependencies. Reviewing a source without editing its text does not
invalidate everything based on it.

Check the source and update the document, or choose **Confirm still
accurate** to record another review against the latest source versions.
Replace an archived source before confirming. If the source itself
still needs review, check it first. The system uses dates and document
relationships. It cannot verify an outside policy, payment system or
website automatically. There are no scheduled emails.

## Agents

Agent access starts **Off**. The owner of an agent can choose **Read**
or **Read and propose** in Knowledge. The workspace's AI setting still
applies. Text retrieved by an agent can reach its model provider.

- In internal conversations, agents can consult Company when enabled.
  Guests and shared channels are excluded.
- Restricted documents require a separate collection grant for the agent
  and its owner, plus a direct conversation between that owner and agent.
  Leave agent grants empty for a human-only collection.
- In an internal public channel, ask an enabled agent to propose a new
  Company document or revise an existing one. Review the proposed diff
  in **Company → Proposals** on the web. Only the requester and company
  managers see the pending proposal. A proposal whose base or source
  changed needs to be drafted again. Agents cannot approve changes.
- These checks govern Yaklet tools. An agent's other tools, local shell,
  files, conversations and model provider have their own permissions.

| MCP tool | Purpose |
| --- | --- |
| `knowledge_collections` | Discover accessible collection IDs |
| `list_knowledge` | List active documents in a collection by path prefix |
| `search_knowledge` | Match word prefixes in paths and Markdown using SQLite FTS5 |
| `grep_knowledge` | Find literal, case-sensitive text with the first matching line per document |
| `read_knowledge` | Get a current document and warnings by ID, optionally checking its version |
| `propose_knowledge` | Suggest Markdown, a change note, review interval and source IDs for review |

Collection defaults to `company`. A result's `next` is the next call's
`offset`, including when a batch had no matches. The agent is instructed
to cite the collection, path and version, and to check flagged claims.

## Storage and testing

The workspace Durable Object checks membership, access and the agent's
conversation before looking up documents. It stores immutable snapshots
in `knowledge_versions`. A SQLite trigger advances `knowledge_heads` and
replaces the active FTS entry on insertion. Archived text and pending
proposals stay out of search. Literal search scans at most 32 documents
per call. Each batch returns up to 10 matches.

Limits include 64 restricted collections per workspace, 200 grants per
collection, 256 documents per collection including archives, 32 KiB of
Markdown per document, a 1–730 day review interval and 20 open proposals.
History is kept in Yaklet. There is no Git sync, automatic deletion of
history or separate backup in the chat export.

Run `cargo test --workspace --locked` from the root and `npm run test:worker`
in `web` to exercise the real Worker with disposable data. The latter
includes access changes, guest isolation, agent grants, review propagation,
search, stale approvals, archive and restore.
