# 0016 · Thmanyah on the landing page, packed

Status: **accepted** · 2026-12-21 · Updates the font part of [0013](0013-landing-page.md) · moved out of this repository by [ADR 0030](0030-hub-and-site-in-a-private-workspace.md)

## Context
The owner wants Thmanyah on the landing page, "scattered" the way their other project (Ghiras, its
ADR 0006) does, not as plain font files. The Thmanyah licence (Arabic text authoritative) allows
embedding the font in websites "only as part of a compiled, packaged or obfuscated product" and
forbids uploading or hosting the font files, any way that lets people download or reuse the font as
font files, and modifying the font. Until now the page used raw `woff2` files, in the dev server only.

## Decision
1. **No font file is ever served, built or committed.** `apps/site/scripts/pack-fonts.mjs` (run by
   `scripts/fonts.ps1` / `fonts.sh`, or `scripts/site.ps1 -Fonts`) reads the owner's own Thmanyah copy
   and writes scrambled copies (`.bin`, magic `NSQ1`, XOR keystream, neutral names such as
   `sans-400.bin`) into `apps/site/local-fonts/`, which git ignores. The raw files are never copied
   into the repository. Unscrambled, the bytes are the original font, so the font is not modified.
2. **The page unscrambles in memory.** `src/lib/brandFonts.ts` fetches the packed files, unscrambles
   them and registers them with `FontFace`. Without them the page uses IBM Plex (SIL OFL).
3. **Where the packed files come from.** The local dev and preview servers answer `/_fonts/` from
   `local-fonts/` (a Vite plugin): only fetches from the page itself (`Sec-Fetch-Site: same-origin`,
   `Sec-Fetch-Dest: empty`); opening a link directly or from another site gives 404. For a hosted page,
   `VITE_FONTS_URL` at build time points the page at a separate font host that answers only NASAQ pages,
   deployed from this PC, never from GitHub (as in Ghiras). That host is not built yet: nothing is
   hosted (attention item A10).
4. **Guard.** `scripts/check-fonts.mjs` fails when git tracks or could add, or `dist/` holds, a
   Thmanyah file, anything in `local-fonts/` other than its `.gitignore`, or any file that starts with
   the pack's magic bytes.

## Risk (accepted by the owner)
Scrambling stops casual downloading, not a determined developer: the font exists unscrambled in the
browser's memory, and the key is in the page's code. Whether this counts as an "obfuscated product" is
Thmanyah's call; written confirmation (Ask@thmanyah.com) is still recommended before hosting. To stop
using it, run `scripts/fonts.ps1 -Remove` (or leave `VITE_FONTS_URL` empty on a hosted build): the
page goes back to IBM Plex with no code change.

## Alternatives considered
- **Raw `woff2` in the dev server only** (ADR 0013): no Thmanyah on any built or hosted page.
- **Plain `@font-face` with font files**: serves downloadable font files; not allowed.
- **IBM Plex everywhere**: allowed, but not what the owner wants.
