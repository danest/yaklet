# Design rules

How yaklet's desktop and web apps should look and behave, each rule with
the reason for it, so whoever changes them next doesn't undo it. Both apps
follow the same rules; where they differ, it says so.

Check a change against the worst case before calling it done:
`script/seed-worst-case` (README, "The worst case") fills a workspace with
the data that breaks things. Look at it at the narrowest window (600 px on
desktop) and at 320 px wide in a browser, as well as at a normal size.

## Text that doesn't fit

- **Decide per field: wrap, cut short, or fold.** Wrap what someone needs in
  full to tell things apart: names and emails in the members list, a name
  on a profile card. Cut short secondary text in a row: a channel in the
  sidebar, a topic in a header. Fold long bodies: a message over about
  thirty lines shows its first fifteen and "Show more". Never cut a number,
  a time or a count.
- **Cut text shows its whole on hover.** On the web, `titleIfCut` gives a
  cut-short element its full text as a tooltip, and only while it's cut.
- **File names are cut in the middle** (`MiddleCut` on the web,
  `text_ellipsis_middle` on desktop). The end is what tells
  `IMG_…_edited.HEIC` from `IMG_…_edited_edited.HEIC`, and the extension.
- **In a row, the name gives way and the time never does.** A name is
  `min-w-0` and truncates; the time, badges and buttons beside it don't
  shrink. Otherwise a long name pushes the time off the edge.
- **A box's hint is one line, ending in "…".** "Message" and a group's eight
  names would otherwise make an empty box five lines tall. The web draws the
  hint over the box, as browsers don't end a placeholder in "…"; the
  desktop input cuts its hint to the box's width.
- **Unbroken strings wrap only when they must.** Long words, links, emails
  and code break where they'd overflow (`break-words`, or
  `overflow-wrap: anywhere` for emails), not anywhere.

## Other languages

- **Each line of a message takes its direction from its first letter**
  (`dir="auto"`), so an Arabic line reads right to left among English ones.
  Topics, bios and statuses do too.
- **Names in a list are isolated** (`isolated` in `web/src/lib/chat.ts`, the
  same marks in the desktop's `title`), so the comma after an Arabic name
  lands on the right side of it.
- Known limit: the desktop app's text engine wraps a right-to-left paragraph
  by its drawn order, so a long Arabic message can wrap its first words onto
  its last line. A short one reads correctly.

## Too many to fit

- **Many of a kind go in a list, not a row of tabs.** A channel's sites are
  one "Sites" tab opening a list, the newest first, with a box to find one
  by name once there are more than eight; the one opened last keeps a tab of
  its own, to go back to in one click. A row of sixty tabs can't be read,
  and three tabs never need to scroll.
- **A row that scrolls sideways says so**, fading at the edge that has more.
  A cut-off item with nothing to say there are more looks like the end of
  the row.
- **Something taller than the screen scrolls.** A profile card with a long
  bio scrolls inside its backdrop, rather than putting its button out of
  reach on a phone.

## Narrow windows and phones

- **The desktop window is at least 600 px wide**: the sidebar and the
  messages at a width they can be read at. Below 900 px, an open thread
  takes the messages' place rather than squeezing in beside them.
- **On a phone, a row's controls go under it.** In the members list the
  name and email get the whole width; the role and Remove sit below.
- **On a phone, the web app behaves like an app** (`styles.css`,
  `__root.tsx`): edge to edge with each part padded clear of the notch and
  the home bar (`env(safe-area-inset-*)`); the keyboard shrinks the page
  rather than covering the box; no grey flash on tap and no wait for a
  double-tap; holding a button doesn't select its label; pulling past the
  chat's top doesn't reload it, while its lists still bounce; the status
  bar takes the top bar's colour.
- **On a touch screen, every field's text is 16px**, or the phone zooms
  into it and stays zoomed. Never by turning zoom off.

## Motion

- **Decide first whether it moves at all, by how often it's seen.** Menus
  opened all day (often from the keyboard), the suggestions while typing,
  switching channels and tabs: no motion, they appear at once. A card, the
  emoji picker, "Jump to recent messages": a quick entrance. Nothing is
  animated after a keyboard shortcut.
- **One curve, ease-out, short.** `--ease-snappy` (`cubic-bezier(0.23, 1,
  0.32, 1)`) moves at once and settles: entrances take 150 ms (200 ms for
  a sheet rising from a phone's bottom edge). Never `ease-in`, which waits
  just when someone's looking. The desktop's motion uses the same kind of
  curve (`ease_out_quint`), at 160 ms.
- **Things appear from a little smaller, never from nothing.** `.appear`
  starts at `scale(0.97)` and clear, grown from where it was opened (its
  `transform-origin`: the emoji picker from the button's corner), with
  `@starting-style`, so there's no mounting state to keep.
- **Hover changes at once.** A highlight that fades (where a jump landed)
  sits under the row's text with its own transition, so it doesn't slow the
  row's hover colour.
- **Presses give a little.** Buttons people press often (Send, a reaction,
  the header's buttons) have `.pressable`: `scale(0.97)` while pressed.
- **Less motion, when asked:** with `prefers-reduced-motion`, entrances only
  fade, and nothing scales or moves.

## Surfaces

- **What floats casts a shadow, not a line.** Menus, the emoji picker and
  cards are `.floating`: a faint ring and two soft shadows, rather than a
  solid border under a heavy shadow. The bar of actions over a message is
  `.floating-low`. Cards on the page are `.raised`.
- **A picture that won't load shows the figure**, not a broken image.

## Finding your way

- **Every pane says where you are and has a way out.** A pane's title has
  a back arrow beside it, to the conversation (on desktop as on the web),
  and Esc does the same; from an integration, the vault or sites, Esc goes
  back to Integrations. Something open over a pane (a card, a picture, the
  emoji picker) takes Esc first, then a question the pane is asking
  (archive this? remove them?) or the pause menu; a token shown only once
  isn't thrown away by Esc. On desktop the pane itself holds the focus when
  nothing in it does, or Esc would go nowhere.
- **A press shows at once.** Buttons and links change on the press, not
  only on release: `.active` on desktop, `.pressable` or `:active` on the
  web.
