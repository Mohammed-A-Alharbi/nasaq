# NASAQ design guide

How to design and build anything for NASAQ (نسق) so it looks like it was always part of the product. `index.html` shows every rule in this file live, in Arabic and English, Night and Day.

## 1. The idea

Nasaq means order: a system arranged by a pattern. The mark is the letter ن, the first letter of نسق, drawn as a bowl holding one dot. The bowl is the governed runtime. The dot is the work it holds.

- **Nothing is sharp.** Corners are generous, actions are pills, strokes end round.
- **Four colours.** Pitch Black is the room, Pine Teal is the brand, Tea Green is the one live thing on screen, White is the text.
- **The dot means live.** A Tea Green dot marks what is running, selected or waiting to be pressed. It is rare on purpose.
- **People read Sans, machines read Mono.** Anything that could be pasted into a terminal is set in Mono and stays left to right.
- **Arabic first.** Layouts are designed right-to-left and checked in English, not the other way round.

The product is a governed runtime where agents plan, edit, test and wait for approval. It should feel calm and exact: the interface of something you trust to keep working after you close the window.

## 2. Logo

| Rule | Value |
| --- | --- |
| On Pine Teal or Pitch Black | White bowl, Tea Green dot |
| On White | Pine bowl, Tea 500 `#9DB65C` dot (Tea Green is too faint on white) |
| On Tea Green | Whole mark in Pine |
| Clear space | One dot's diameter on every side |
| Smallest mark | 16 px on screen, 6 mm in print |
| Wordmark | IBM Plex Sans Arabic SemiBold: "nasaq" lower case, «نسق» |
| In running text | NASAQ in English, نسق in Arabic |
| App tile | Pine Teal, 23% corner radius, mark box at 74% of the tile; 86% at 32 px and below |
| Arabic lockup | Mark sits to the right of the word. The mark never mirrors. |

Do not recolour the dot outside the palette, flip or rotate the mark, stretch it, add effects, or put white on Tea Green.

Files are in `assets/logo/`. `-on-dark`, `-on-light` and `-on-tea` have fixed colours; `nasaq-mark.svg` and `nasaq-lockup-*-mono.svg` use `currentColor`.

## 3. Colour

Night is the default theme. Components use **roles**, never raw palette values.

| Role | Night | Day | Use for |
| --- | --- | --- | --- |
| `bg` | `#0C0808` | `#FFFFFF` | The app background |
| `surface` | `#151211` | `#F6F7F2` | Cards, sidebar, bars: things that sit in the page |
| `raised` | `#1E1B1A` | `#FFFFFF` | Inputs, menus, toasts, dialogs |
| `sunken` | `#070505` | `#ECEEE6` | Tracks, wells, code blocks |
| `border` | `#2B2726` | `#DFE2D6` | Hairlines |
| `border-strong` | `#3E3A38` | `#C2C7B5` | Borders of controls |
| `text` | `#FFFFFF` | `#0C0808` | Primary text |
| `text-muted` | `#A8A5A1` | `#55584F` | Secondary text |
| `text-subtle` | `#7B7774` | `#80857A` | Placeholders, decorative icons only |
| `primary` | `#CDDFA0` | `#335145` | The main action: Tea Green on Night, Pine Teal on Day |
| `on-primary` | `#0C0808` | `#FFFFFF` | Text on `primary` |
| `primary-soft` | `#1F2F28` | `#E6EFCF` | Selected nav item, soft buttons, icon tiles |
| `on-primary-soft` | `#CDDFA0` | `#263D34` | Text on `primary-soft` |
| `brand-ink` | `#FFFFFF` | `#335145` | The bowl of the mark |
| `dot` | `#CDDFA0` | `#9DB65C` | The dot of the mark; running and live indicators |
| `success` / `warning` / `danger` / `info` | `#8FD3A0` `#E8B95A` `#F28E7C` `#94B4F5` | `#2E7D4F` `#96600A` `#B8402D` `#2D5FB8` | Status, each with a `-soft` background |

Rules:

1. One `primary` filled element per region. A second important action is `soft` or outlined.
2. One live `dot` indicator per region. If three things are running, show a count beside one dot.
3. Status colours carry meaning only, always with an icon or a word. Success green sits close to the brand greens, so never rely on colour alone.
4. Terminal output keeps a Pitch Black background in both themes.
5. The ramps (`pine`, `tea`, `ash`) are for illustration and marketing. If a component seems to need a ramp colour, add a role to all three token files instead.

## 4. Type

| Role | Family | Size / weight | Use for |
| --- | --- | --- | --- |
| Display | Sans | 52 / 600 | One per marketing page or onboarding screen |
| Title 1 | Sans | 38 / 600 | Section titles in long pages |
| Title 2 | Sans | 28 / 600 | Page titles, dialog titles |
| Title 3 | Sans | 22 / 600 | Card titles, top-bar title |
| Heading | Sans | 17 / 700 | Headings inside cards and panels |
| Body | Sans | 15 / 400 | Default text and controls |
| Label | Sans | 13 / 500 | Field labels, nav, small buttons |
| Caption | Sans | 12 / 400 | Metadata, hints |
| Code | Mono | 13 / 400, 1.65 leading | Commands, paths, branches, hashes, routes, diffs, logs |

- Sans is IBM Plex Sans Arabic (Arabic and Latin in one family). Mono is IBM Plex Mono. Both are under the SIL Open Font License, so they can be bundled in the app and served on the web.
- Weights: 400 text, 500 labels and buttons, 600 titles, 700 headings. Nothing lighter than 400.
- Sentence case everywhere. No all-caps labels.
- Latin titles are tracked at −0.02em. Arabic is never letter-spaced.
- **Arabic:** the root size is 4% larger and line height gains 0.2. Use Western digits (0–9) in both languages.
- **Mixed direction:** code inside an Arabic sentence stays left-to-right. Wrap it in `<code class="n-code">` on the web; in Flutter wrap it in `Directionality(textDirection: TextDirection.ltr)`. Code blocks, diffs and terminals are always LTR and left-aligned.

## 5. Space, shape, elevation

**Space** is a 4 pt scale: 4, 8, 12, 16, 20, 24, 32, 40, 48, 64.

**Radius:**

| Token | px | Use |
| --- | --- | --- |
| `xs` | 8 | Badges, menu rows, checkboxes, key caps |
| `sm` | 12 | Nav items, icon tiles |
| `md` | 16 | Inputs, option cards, banners, code blocks, diffs |
| `lg` | 24 | Cards, toasts, panels, composer, approval card |
| `xl` | 32 | Dialogs, sheets, hero blocks |
| `pill` | 999 | Buttons, chips, routes, segmented controls, nav pills |

No square corners anywhere. An inner radius equals the outer radius minus the padding between them.

**Elevation** has three levels:

| Level | Looks like | Used by |
| --- | --- | --- |
| Sits | `surface` + hairline `border`, no shadow | Cards, sidebar, bars, tables, diffs |
| Floats | `raised` + hairline + `shadow-1` | Menus, popovers, selected segment |
| Overlays | `raised` + hairline + `shadow-2`, scrim if modal | Toasts, dialogs, sheets |

Control heights: 32, 40, 48. Inputs are 44. Touch targets on mobile are at least 44.

## 6. Motion

- **Arrive** with `cubic-bezier(.2,.9,.25,1.12)` over 200–340 ms: drop in, overshoot slightly, settle. Toasts drop 22 px from above.
- **Leave** with `cubic-bezier(.4,0,1,1)` in 200 ms or less.
- **Loading** is the dot rolling from lip to lip of the bowl, one swing per second. Do not introduce another spinner.
- **Running** is a Tea Green dot that beats every 1.4 s (`.n-status--run`).
- Motion answers an action or shows live work. Nothing else moves.
- With reduced motion on, movement becomes a fade and the loading dot pulses in place.

## 7. Icons

- 24 px grid, 1.75 px stroke, round caps and joins, no fills. Rectangles have 3–4 px corners.
- One idea per icon. Dots are zero-length round strokes at 2.6 px.
- Sizes: 16 in small buttons and badges, 20 by default, 24 in empty states.
- Icons take the colour of the text beside them. Only status icons use status colours.
- **Mirroring in Arabic:** arrows, chevrons and "log out" mirror. Terminal, code, play, checks, clocks, search and the logo do not.

To add one: draw it in `js/nasaq.icons.js`, add its name to `DIRECTIONAL` if it mirrors, then run `node tools/export-icons.mjs`.

## 8. Writing

- Buttons say what happens: "Start run", "Approve once", "Rewind to here". Never "Submit" or "OK".
- An action keeps its name: "Stop run" produces "Run stopped".
- Say what the agent did and where: "Edited 6 files in `src/auth/`". Give numbers.
- Errors state what happened and what to do: "Tests failed. 3 of 42 failed in `src/auth/session.rs`." No apology, no vagueness.
- Approvals state the exact command and what it can reach. The safe choice is always available.
- Empty screens invite one action.
- Arabic copy is written, not translated word for word. Use «…» for quotes. Commands, paths and route names stay in Latin script.

## 9. Feedback: which component

| Situation | Component |
| --- | --- |
| A run or step finished | Toast, `success`, 5 s |
| The agent needs approval | Approval card in the run, plus a toast that stays, the bell rings, and the item appears in the notification panel |
| A long step is running | Step row with the spinner; optionally a `loading` toast that updates in place |
| Something failed | Toast, `danger`, stays until dismissed, with "Open log" |
| A threshold was crossed (spend at 80%) | Toast, `warning`, 8 s |
| A condition blocks the whole app (daemon not running) | Banner at the top of the page |
| One field is wrong | Field error text under the input |
| Something destructive needs confirming | Dialog, with the verb repeated on the danger button |

Never show more than four toasts. On phones they appear at the top so they do not cover the bottom bar.

## 10. When you need a new component

1. **Compose first.** Most "new" components are a card, a list row, a status and a button arranged differently.
2. **Sits or floats?** That decides its colours and shadow (section 5).
3. **Round it by size.** Under 32 px tall: `xs` or `pill`. Controls and code: `md`, or `pill` if it performs an action. Containers: `lg`. Overlays: `xl`.
4. **Spend Tea Green once.** One primary action and at most one live dot per region.
5. **Sans for people, Mono for machines.** Type from the scale; no new sizes or weights.
6. **Both directions.** Logical properties only. Test in Arabic with a long label and a line that mixes Arabic with a file path.
7. **Every state.** Default, hover, pressed, focus-visible, disabled, running, waiting for approval, failed and empty, in Night and Day.

Conventions:

- CSS classes: `.n-component`, `.n-component__part`, `.n-component--variant`; state as `aria-*` or `.is-state`.
- Private custom properties inside a component start with `--_`.
- No hex values, pixel font sizes or `left`/`right` in component CSS (code blocks, diffs and terminals are the one place `direction: ltr` is set on purpose).
- Flutter widgets read colours from `Theme.of(context).colorScheme` and `Theme.of(context).extension<NasaqTokens>()`, and sizes from `NasaqRadius` / `NasaqSpace`.

### Checklist before it ships

- [ ] Built from tokens only; no new colour, size, radius or shadow
- [ ] No sharp corners
- [ ] One primary action and one live dot at most
- [ ] Works in Arabic and English; directional icons mirror; code stays LTR
- [ ] Works in Night and Day
- [ ] Keyboard focus is visible; touch target at least 44 px on mobile
- [ ] All states designed, including waiting for approval, failed and empty
- [ ] Motion uses the settle easing and has a reduced-motion fallback
- [ ] Copy follows section 8
- [ ] Added to `index.html`

## 11. Web to Flutter

| Web | Flutter |
| --- | --- |
| `css/nasaq.tokens.css` | `flutter/nasaq_theme.dart` (`NasaqColors`, `NasaqTokens`, `NasaqRadius`, `NasaqSpace`, `NasaqMotion`) |
| `.n-btn--primary` / default / `--ghost` / `--soft` | `FilledButton` / `OutlinedButton` / `TextButton` / `FilledButton.tonal` |
| `.n-input` | `TextField` |
| `.n-card` | `Card` |
| `.n-sidebar`, `.n-rail`, `.n-bottombar` | Custom `Column` at 264 wide or `NavigationDrawer`, `NavigationRail`, `NavigationBar` |
| `.n-dialog` | `AlertDialog` |
| `.n-toast` | A custom overlay entry following section 9; `SnackBar` is themed as a fallback |
| `.n-codeblock`, `.n-terminal`, `.n-diff` | Custom widgets using `NasaqFonts.code`, wrapped in `Directionality(textDirection: TextDirection.ltr)` |
| `.n-steps`, `.n-approval`, `.n-composer` | Custom widgets; spec is the CSS |
| `.n-icon` | `SvgPicture.asset('assets/icons/<name>.svg')` with a `ColorFilter`, flipped for directional icons in RTL |
| `.n-mark`, `.n-spinner` | `nasaq-mark-bowl.svg` plus a `Container` dot; the spinner rotates the dot ±38° about a pivot above the bowl |

Keep `tokens.json`, `css/nasaq.tokens.css` and `flutter/nasaq_theme.dart` in step. Change a value in all three or in none.
