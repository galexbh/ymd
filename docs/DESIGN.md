---
name: ymd
description: A desktop register for yt-dlp drawn in glass. Every download gets a number, a state and a place on the shelf.
colors:
  surface: "#eef1f2"
  surface-2: "#e1e6e8"
  surface-sunken: "#e5e9eb"
  surface-raised: "#f8fafa"
  surface-hover: "#e4e9eb"
  text: "#172024"
  text-muted: "#4b5a61"
  text-faint: "#6b7a81"
  text-disabled: "#8b989e"
  rule: "#c3ccd0"
  rule-strong: "#8e9ca3"
  accent: "#5b3fc4"
  accent-hover: "#4f2eb3"
  accent-active: "#431aa2"
  accent-soft: "#e0dfff"
  on-accent: "#ffffff"
  danger: "#a8281f"
  danger-hover: "#93190f"
  danger-soft: "#f5dcd8"
  on-danger: "#ffffff"
  warning: "#7a5300"
  warning-soft: "#f2e4c7"
  dark-surface: "#1b2427"
  dark-surface-2: "#151d20"
  dark-surface-sunken: "#131a1d"
  dark-surface-raised: "#222c30"
  dark-surface-hover: "#253035"
  dark-text: "#e2e8e9"
  dark-text-muted: "#9eacb1"
  dark-text-faint: "#7f8f95"
  dark-text-disabled: "#5e6d73"
  dark-rule: "#2f3c42"
  dark-rule-strong: "#4a5a62"
  dark-accent: "#a996ff"
  dark-accent-hover: "#b8abff"
  dark-accent-active: "#c7bfff"
  dark-accent-soft: "#312c4b"
  dark-on-accent: "#11171a"
  dark-danger: "#f2877a"
  dark-danger-hover: "#ff9c8f"
  dark-danger-soft: "#42272a"
  dark-on-danger: "#11171a"
  dark-warning: "#d9b25e"
  dark-warning-soft: "#3a3020"
  brand-violet: "#5b3fc4"
typography:
  headline:
    fontFamily: "Segoe UI Variable Display, Segoe UI Variable Text, Segoe UI Variable, Segoe UI, -apple-system, BlinkMacSystemFont, system-ui, Ubuntu, Cantarell, Noto Sans, Helvetica Neue, Arial, sans-serif"
    fontSize: "1.512rem"
    fontWeight: 600
    lineHeight: 1.4
    letterSpacing: "-0.01em"
  title:
    fontFamily: "Segoe UI Variable Display, Segoe UI Variable Text, Segoe UI Variable, Segoe UI, -apple-system, BlinkMacSystemFont, system-ui, Ubuntu, Cantarell, Noto Sans, Helvetica Neue, Arial, sans-serif"
    fontSize: "1.26rem"
    fontWeight: 600
    lineHeight: 1.3
  section:
    fontFamily: "Segoe UI Variable Text, Segoe UI Variable, Segoe UI, -apple-system, BlinkMacSystemFont, system-ui, Ubuntu, Cantarell, Noto Sans, Helvetica Neue, Arial, sans-serif"
    fontSize: "0.875rem"
    fontWeight: 600
    lineHeight: 1.45
  body:
    fontFamily: "Segoe UI Variable Text, Segoe UI Variable, Segoe UI, -apple-system, BlinkMacSystemFont, system-ui, Ubuntu, Cantarell, Noto Sans, Helvetica Neue, Arial, sans-serif"
    fontSize: "0.875rem"
    fontWeight: 400
    lineHeight: 1.45
  body-sm:
    fontFamily: "Segoe UI Variable Text, Segoe UI Variable, Segoe UI, -apple-system, BlinkMacSystemFont, system-ui, Ubuntu, Cantarell, Noto Sans, Helvetica Neue, Arial, sans-serif"
    fontSize: "0.8125rem"
    fontWeight: 400
    lineHeight: 1.45
  label:
    fontFamily: "Segoe UI Variable Text, Segoe UI Variable, Segoe UI, -apple-system, BlinkMacSystemFont, system-ui, Ubuntu, Cantarell, Noto Sans, Helvetica Neue, Arial, sans-serif"
    fontSize: "0.75rem"
    fontWeight: 400
    lineHeight: 1.45
  figure:
    fontFamily: "Cascadia Mono, SF Mono, ui-monospace, Menlo, Consolas, Ubuntu Mono, DejaVu Sans Mono, Liberation Mono, monospace"
    fontSize: "0.875rem"
    fontWeight: 400
    lineHeight: 1.45
    letterSpacing: "0"
    fontFeature: "\"tnum\" 1"
rounded:
  xs: "5px"
  sm: "9px"
  md: "10px"
  lg: "14px"
  xl: "18px"
  full: "999px"
spacing:
  "1": "4px"
  "2": "8px"
  "3": "12px"
  "4": "16px"
  "5": "20px"
  "6": "24px"
  "8": "32px"
  "10": "40px"
---

# Design System: ymd

The values live in `src/styles/tokens.css` and the component CSS. This page says what each thing is for and the rules that are not visible in the code. `pnpm dev:mock` with `?gallery` shows every component in both themes.

## Overview

**North star: a lit register behind glass.** ymd files every download: it gets a number, moves through the register and ends in the catalog. The window is a softly lit ground, and the things you act on are panels of glass and cards resting on it. The palette is cool grey with one violet; red only means something failed.

- One violet for action, progress, focus and the current place.
- Two materials: **glass** for the few panels that float, **cards** for everything else.
- A state is an icon plus a word, never colour alone.
- Progress is exact: the bar's fill is the real share.
- Every item carries a six-digit number.
- Theme, accent, density, corners and text size belong to the user, and every combination stays legible.

## Materials

| Material | Class | Where | Notes |
|---|---|---|---|
| Ground | `--ground` on `body` | The whole window | Three fixed radial glows: accent under the rail, accent at the bottom right, cool grey at the top. The app draws it; the desktop never shows through. The title strip paints the same ground, so content vanishes under it with a short fade and never tints it. |
| Glass | `.glass` | Rail, the counter panel in Recibir, the floating bar in Registro and in Catálogo, the bridge panel in the extension | Blurs what is behind it. `--radius-xl`, light border, soft shadow. |
| Bar glass | `--glass-bar` | The floating bar in Registro and in Catálogo, the note while files are dragged over the window | Denser, because thumbnails of any colour pass under it. |
| Card | `.card` | Downloads, sections, tables, empty states | Same look without blur. `--radius-lg`. |
| Solid | `--surface-raised` | Menus, dialogs, tooltips, toasts | Opaque: they land over anything. |
| Well | `--well` | Segmented controls, read-only values, info notices | A recess inside a card. |

**The Few Panes Rule.** Blur costs a repaint of everything behind it. A list item, a table row or anything that repeats is a card, never glass.

**The Opaque Rule.** With reduced transparency, forced colours or no blur support, glass, cards, controls and wells become solid surfaces and the ground goes flat. Every translucent token has an opaque counterpart (tested).

## Colors

Components read semantic tokens only, and both themes define the same set (tested).

- **Violet** (`accent`): primary button, bar fill, active states, focus ring, current icon, count badge, links. `accent-soft` is its wash for chips and marks; `--tint` is the translucent wash for the current place and selected rows.
- **Text ramp**: `text`, `text-muted` (descriptions, units, column heads, the N.º prefix), `text-faint` (icons and placeholders of missing things, never sentences), `text-disabled`.
- **Lines**: `--line` inside cards and glass. `rule` and `rule-strong` only for solid surfaces and control outlines that need 3:1.
- **Red** (`danger`): something failed or is about to be destroyed for good. Never brand, emphasis or progress.
- **Ochre** (`warning`): caution, as a tag, notice or icon. Never an action.
- There is no green. `success` resolves to the accent: a finished download is archived, not "OK".
- **Brand violet**: the fixed colour of the app icon, favicon and installer art. Inside the app the mark follows the live accent.

**The Clamped Accent Rule.** A user-chosen accent is never shown raw: `src/theme/accent.ts` moves its lightness until it reaches 4.5:1 on every surface, and Apariencia says so when it had to. `src/styles/__tests__/tokens.test.ts` repeats the check over the composited glass, cards and wells with the eight inks and three extreme colours. If you change a glow, an alpha or a surface, that test decides.

**The Bare Ground Rule.** Accent-coloured text sits on glass, a card or its own wash, never on the ground, where the glow eats its contrast.

## Typography

System faces only: the app runs offline. The sans carries words and the mono carries figures.

- **Headline**: the screen title, in the title strip. One per screen.
- **Title**: the video title in the counter panel.
- **Section**: 14px semibold in sentence case, above its card.
- **Body** and **Body-sm**: text, and descriptions, hints and table cells. Prose is capped at 68ch.
- **Label**: names of facts, column heads, card metadata.
- **Figure**: numbers, sizes, speeds, times, percents, versions and paths in tabular mono with a slashed zero.

Nothing is set in capitals or tracked out. All sizes follow the user's text scale (0.875 to 1.25), and so do control and row heights.

**Numbers.** `N.º 000123` (es) and `No. 000123` (en): six digits, the prefix in the sans and muted, joined by a non-breaking space. In a table whose column already says N.º the prefix stays for screen readers only. A row without a number shows an em dash. Filing dates read `08 oct 2026`.

## Layout

- **Window:** on Windows ymd draws its own minimize, maximize and close buttons; on macOS the native ones sit over the rail; Linux keeps the system title bar. The 3.5rem title strip is the drag area.
- **Rail:** a floating glass panel, 11.5rem wide. At 1000px and below it folds to 4.125rem: icons only, with labels kept for screen readers.
- **Screens** fill the width, and the title column absorbs the extra space. No list or table scrolls sideways from 880px to 2560px (`e2e/layout.spec.ts`).
- **Recibir:** one glass panel holds the counter and, under a line, what was handed over (the video, a batch or an error). The session's downloads follow as cards. The counter drops the link to its own row at 800px of its own width; on windows 700px tall or less the panel compacts so the list stays in view. What the person decides for this link (**Álbum**, and then **Tramo** and the one-off options, folded) goes under its facts, and the next link begins without it.
- **Registro:** filters with their counts, the cards, and a floating bar with the total speed, pause and resume for everything, and the scheduled start.
- **Add-ons:** a shelf of cards, each with its picture, name, one line and state. The whole card opens a wide dialog with what it does, its facts and its actions. Pictures share one violet ground, so they work in both themes. An add-on that has to be set up (Telegram) does it in that same dialog, one step at a time, and goes on by itself when it can tell that the step is done. If there is more than one way to use it, it asks first: one radio card per way, side by side, with what each gives, what it asks for and its steps.
- **Catálogo:** each row keeps **Abrir archivo** and **Mostrar en la carpeta** in sight, and everything else in one **⋯** menu. While something works on a file, its X joins them. New actions go in the menu, never as another button. An action may have a second line with what will happen; one that can't be chosen stays in the list with the reason there.
- **Álbumes:** one line of tiles over the list, never two: what does not fit goes in **Ver todos**, a list with a search. A tile is a toggle with the accent as its border, and the open one is always in the line. The title of the screen becomes the name of the album, with the arrow back, and what works on the whole catalog is not there meanwhile. When what had the focus goes, the next thing in its place gets it, or the title.
- **Selecting in Catálogo:** **Seleccionar** puts a checkbox at the start of each row and the floating bar below, with how many there are, what can be done with them and **Cancelar**. It is the same bar as in Registro (`FloatingBar`), and the list keeps room under it for what has the focus. Pressing the row does not select it, and the row is not tinted. A checkbox for several files at once has a third state, a dash, for «some of them».
- **Karaoke:** when some song is in an album, a list with its label at the side goes over the songs. At the end of a song the next one of that album is the main answer, in a line of its own: it opens **Antes de cantar**, and nothing starts by itself.
- **Dependencias:** the tools table and two cards of the same height. What a card is about sits behind an information icon next to its title, with **Más información** as its tooltip.
- **Ajustes:** the section index on the left, titled cards on the right. In Apariencia each choice is a row: icon and name left, control right.
- **Spacing** is a 4px grid multiplied by density (1 or 0.78).

## Shapes

Corners follow the user's choice: **Rectas** (all 0), **Suaves** (default, the front matter values) and **Redondeadas** (larger). By size: `xs` checkboxes and keys, `sm` thumbnails and menu rows, `md` notices and rail items, `lg` cards and menus, `xl` glass and dialogs, `full` buttons, fields, chips and bars.

**Shadows.** `--glass-shadow` for floating glass, `--card-shadow` barely lifts a card, `--shadow-overlay` for menus, dialogs, tooltips and toasts. No others.

## Components

### Download card
Thumbnail (or the kind's icon while there is none), title, and the percent while it runs. The bar appears for running stages, and stays, gray and still, on a download that is paused or back in the queue. The line below has the state chip, the number and the preset; at its right, the live figures ("33,4 de 90,3 MiB · 9,9 MiB/s · Resta 0:06") or the filing date. Actions close the card. A failure opens its notice inside the card, with the next step.

Each card subscribes to its own job: a progress event re-renders that card and nothing else (tested).

### Status chip
| Stage | Icon | Look |
|---|---|---|
| queued | clock | well |
| downloading, merging, postprocessing | download, combine, file-cog | violet wash |
| paused | pause | well |
| done | circle-check | no fill, violet icon |
| error | circle-alert | red wash |
| canceled | ban | no fill, muted |

Finished states have no fill so that running and failed ones stand out in a long list. When a mounted chip changes to done, its check pops once (180ms); one that mounts already done stays still. A hidden prefix tells screen readers the word is a state.

### Progress bar
A 6px track with a violet fill (gray when nothing is moving it) whose width is exactly value ÷ total: no easing, no rounding, no transition. With an unknown total the track is hatched and still. The figures sit beside the bar, never inside it.

### Controls
- **Buttons** are pills: primary (one per view), secondary (translucent, outlined), ghost, and danger only in the confirmation of something irreversible. Inside an error notice the main action is secondary.
- **Fields and selects** are pills too. In the counter the link field drops its outline, since the panel is its frame; the ring still shows on focus. A select cuts a long choice with an ellipsis, and its open list wraps it.
- **Segmented control**: a well with one raised pill. Options may carry a count, which is part of their name.
- **Stepper**: a value between a minus and a plus, in a well (**Tono**). At the end of the range the button is muted and keeps the focus.
- **Menu**: hangs from a **⋯**, or from any button with a chevron when what it holds is worth a name (**Cantar en línea**). Each action may have a line with what it is for.
- **Checkbox and playlist entries** always draw their mark. A selected entry gets a violet ring and a check.

### Notices
Soft wash of the tone, an icon, the text, and the actions at the right while they fit. They always say the next step and may show yt-dlp's own line in mono.

### Icons
Lucide only, stroke 1.75, 16px (14 in chips and metadata, 18 in notices and settings). Decorative: the control carries the name.

### Brand mark
Filed cards with a download arrow. Three drawings (16, 24 and 64 grids) live in `src/assets/brand/geometry.ts`; `node scripts/brand.mjs` writes every file that shows the mark, including the favicon, the app, tray and extension icons, and the installer art. Don't edit those by hand.

### Motion
State changes only: 150ms for hover and colour, 200ms for a dialog, 180ms for the check. With reduced motion nothing animates. The stage of karaoke is the one exception, with the limits below.

### Singing
The one screen that is not the app's world: the side panel goes away and the song is all there is.

- It has tokens of its own, `--sing-*`. The bar above and the one below are night in both themes, as in a theater; the band between them, where the lyrics go, is paper in the light one and violet in the dark one.
- The line being sung is the largest text of ymd, and the next one is below, smaller and muted. What has been sung changes colour from left to right, word by word. Where the times of the words are not certain, the whole line does.
- With a microphone, half of the screen is for the notes: bars on a night of its own, in both themes, that come from the right. The voice is a line over them, gold while it is right and lilac while it is not, and what was sung right fills its bar with pink. They never cover the lyrics.
- How each line went is a paper tag over the notes, with its word: gold, pink, lilac or grey. The points are the one large figure of the bar above.
- That colour and the bar above follow the song between two notices of the program: here time is what is shown, and it can be known. It is the exception to progress that is never estimated.
- With reduced motion, words change whole and nothing slides, but the notes still come: they are the song. The tag of a line stays until the next one.
- In the whole screen it is read from a sofa: the lyrics grow with the width, and the bar below and the cursor go away while nobody touches anything. The bar keeps its room, so nothing moves when it comes back, and its edge fades into the band before the lyrics.
- The bar below has what is changed without stopping: the timing of the lyrics, the key and the volumes. It is one line at 1180px and two at 880px, whatever they say. Toasts come at the top, so that they cover none of it.

#### The stage
With a microphone, a theater of cut paper takes the upper part, and a character acts with who sings. It is the only thing in ymd that moves for the sake of it, so it has limits:

- It is only on this screen, and only while somebody sings or has just sung. Nothing moves in a pause, and after the results it rests in some seconds.
- It is an extra for the eyes. What it says is also in text, it changes no points, and **Sin escenario** takes it away. There are several, and they only change what is drawn.
- The notes hang in front of it as a sheet of paper, and the lyrics have a band of their own. When there is little room, the character shrinks; the text never does. One that takes more room than the two of ymd is drawn smaller.
- The lamps change their light with the beat, by little and never more than three times a second. Nothing blinks, shakes or covers the screen, except the curtain between two turns.
- With reduced motion it is a still picture, that changes only with a turn, the lights or the results.
- If the computer can't keep 40 frames a second, the scenery goes first and then the characters, and a line says so.
- Everything is paper: flat pieces cut with scissors, with a soft shadow between sheets, and no gradients on them. No sacred or national symbols as ornament. The paper theater is in the violets, corals, pinks and golds of `--sing-*`; every other stage has a palette of its own. In all of them the light of the lamps, the sheet of the notes and the lyrics are the ones of ymd, and the right two thirds of the sky stay calm.
- A character celebrates and cheers. It never makes fun of a line that went away.

#### The wings
While nobody sings, an online room is a still picture of the same paper: those who are in it, in line behind the curtain, and the door where others call.

- It only changes when the room does: somebody comes in, a lamp is lit, the curtain opens. Each change takes 280ms, once, and at rest there is no frame nor timer. With reduced motion it changes at once.
- Everything in it is also in the labels under it, in the same columns, with a word and an icon for how each one is. The keyboard does the same as the pointer: what is dragged can also be moved from the menu of each label.
- A lit lamp is somebody who is ready, the shade is somebody who is missing the song, and only the shape is left of who lost the connection.
- What there is to do is in one calm card below, and only one button stands out at a time: inviting, letting somebody in, choosing the song or beginning.
- What only some need is not there until they do: changing the invitation shows up once somebody was refused, or when nobody else fits at the door. Then the new one is the button that stands out, until it is copied.
- When somebody sings, it gives way to the stage, with the limits of above. Whoever calls at the door is then told in the footer, in the place of the turns: nothing covers the notes nor the lyrics, and the stage does not change its size.
- What could not be done is told over the picture, once, and it goes away: the button to try again is below, and nothing covers it.
- When the lyrics come is set next to them, in a margin that they never get to, also while somebody else sings.

#### The window of stages
Where the place is chosen, from the card **Escenario** of **Antes de cantar**:

- Each card is the stage itself, put together in small by the code that draws the large one, with its lamps on. It is never a picture apart, so it can't be different from what comes later.
- It blooms while somebody looks at it, for less than five seconds, and never with reduced motion. The others are still.
- To sing without a stage is one more card, and the last one. The stage that there was is kept for when they come back.
- It is the same window as the one of characters, with its gallery and its **Crear el mío**: what is learned in one works in the other. Only the pictures change, that are wide here, and what is said of each piece.
- In the gallery each picture is asked for when it is in sight. Until it comes, and when it can't come, its place measures the same.

#### The window of characters
Where each one chooses who acts for them. The characters are what one looks at, and the rest is as quiet as any dialog of ymd:

- Each one is whole on a bit of stage: a night, a moon and a floor, flat and from `--sing-*`, the same in both themes. Around it there is only a name and one muted line. The moon is lit for the one that is chosen, that also has the accent border and a check.
- They are still. One waves and sways while somebody looks at it, for less than five seconds, and never with reduced motion. The only stage here is the one of **Crear el mío**, for what is being tried.
- Choosing is one click and it is done: nothing closes, and there is nothing to accept.
- The window measures the same in all its views, so **Volver** and **Listo** stay where they were.
- What others wrote, a name or an author, is text on one line, cut with an ellipsis; the card of the character has all of it.

#### The way into an online room
Creating a room and coming into one share a page: the theater of paper on top, seen from its wings or from its door, and under it what to do.

- The picture says how far it is, and the text says it too: the lamps light as the steps are done, the curtain and the door open when the room is ready, a light at the door while somebody calls. It is still, and a screen reader skips it.
- On the left there is one thing to do; on the right, what is worth knowing before it. When the moment changes, the keyboard goes to its title.
- What gives away something is said before the button that does it: how wide the permission is, who will hear, who could record.
- An invitation and a permission are secrets: their fields show dots, and no notice repeats them. An invitation is in sight only where its host copies it.
- A room goes on while somebody looks at something else. A card over the songs says what waits for them there, in one line, with the way back; it takes the place of **Cantar en línea**. In another section, a single notice says who is at the door until nobody is; it only leads to the room, where the host sees them.

## Browser extension

The popup and the welcome page import the app's `base.css` and tokens, so a token change reaches them on the next build. The popup is the same world at 360px:

- "Puente con ymd" is its one glass panel: the state chip, the facts, the notice if something failed, and "Enviar ahora". "Esta página" and "Sitios permitidos" are cards.
- Browsers cap a popup at 600px. Connected and with two sites it must fit without scrolling (`extension/e2e`).
- The CSP allows no inline script or style: the three state icons are in the markup and CSS shows the one that matches `data-state`.
- The welcome page puts each step in a card and draws the browser toolbar with the real 16px icon.

## Don'ts

- Don't add a second accent, a green "success", or red for anything but failure and irreversible actions.
- Don't put glass on glass, or on anything that repeats.
- Don't animate, smooth or estimate progress. A song being sung is the exception.
- Don't take the motion of the karaoke stage anywhere else than the windows of characters and stages. The wings of a room only go from one picture to the next.
- Don't tell states or selection apart by colour alone.
- Don't use capitals, tracking or a type size above the headline.
- Don't add webfonts, icons from another set, emoji, or third-party marks such as YouTube's logo.
