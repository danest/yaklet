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

- **A row that scrolls sideways says so.** The page tabs fade at the edge
  that has more, and the chosen tab scrolls into view. A cut-off tab with
  nothing to say there are more looks like the end of the row.
- **Something taller than the screen scrolls.** A profile card with a long
  bio scrolls inside its backdrop, rather than putting its button out of
  reach on a phone.

## Narrow windows and phones

- **The desktop window is at least 600 px wide**: the sidebar and the
  messages at a width they can be read at. Below 900 px, an open thread
  takes the messages' place rather than squeezing in beside them.
- **On a phone, a row's controls go under it.** In the members list the
  name and email get the whole width; the role and Remove sit below.
