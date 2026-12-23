# ADR 0013 — Landing page: a React + Vite app, with Thmanyah only for local preview

**Status:** accepted · 2026-12-20 · moved out of this repository by [ADR 0030](0030-hub-and-site-in-a-private-workspace.md)

## Context

The owner asked for a landing page for NASAQ (نسق) "with font Thmanyah … in both English/AR and use
nasaq brand kit", as a React web app (not React Native), taking layout ideas from the landing page of
another of the owner's projects. The page explains the two apps (terminal and desktop), the pipeline,
model choice, Hiraf and Wasla, safety, platforms and installation, in Arabic (default, right to left)
and English, in the Night and Day themes.

Thmanyah's licence (summarised from its Arabic text, which is authoritative) allows embedding the font
in websites and apps only as part of a compiled, packaged or obfuscated product, and forbids uploading
or hosting the font files on any server or platform (GitHub included), any use that lets people
download or extract them, modifying them (no subsetting or conversion), and anything it does not
explicitly allow. Exceptions need written permission from Thmanyah. A normal web font (`@font-face`
pointing at a `.woff2`) is a downloadable file, so it is not allowed on a hosted page.

## Decision

1. **`apps/site/`: React 19 + TypeScript + Vite 8.** Packages: `react`, `react-dom`, `vite`,
   `@vitejs/plugin-react`, `typescript`, `@types/react`, `@types/react-dom`, pinned to exact versions.
   No UI kit, no CSS framework, no router, no i18n library. Styling is plain CSS over the brand
   variables (`brand/css/nasaq.tokens.css`, imported from the repository root so there is one copy);
   icons come from the brand sprite. Copy lives in `src/i18n/ar.ts` and `en.ts`; tests check both have
   the same keys and the same code spans.
2. **Thmanyah is local only** (superseded by [0016](0016-thmanyah-packed-font.md): packed copies, never font files). `apps/site/scripts/fonts.ps1` / `fonts.sh` copy the owner's licensed
   Thmanyah Sans and Serif Display `woff2` files into `apps/site/local-fonts/`, which git ignores. Only
   the dev server serves that folder (a Vite plugin with `apply: 'serve'`, same-origin requests only),
   and the loader that asks for it is imported under `import.meta.env.DEV`, so a production build has
   neither the files nor a reference to them. Without them, and in every build, the page uses the
   brand fonts (IBM Plex Sans Arabic and IBM Plex Mono, SIL OFL, which allows bundling).
3. **A guard.** `apps/site/scripts/check-fonts.mjs` (Node built-ins) runs in `npm test` and before and
   after `npm run build`. It fails when git tracks, or could add, a file whose path names Thmanyah, or
   any font file (by extension or by its first bytes) that is not an IBM Plex font; with `--dist` it
   also checks every file in `dist/` and that no built file refers to `local-fonts/`.
4. **Launchers** `scripts/site.ps1` and `scripts/site.sh` install the packages when needed and start
   the dev server; `-Fonts` / `--fonts` copies the local fonts first.

## Brand deviation

The brand guide sets IBM Plex Sans Arabic for everything people read. The owner chose Thmanyah for this
page. It applies only when the local copy is loaded: Thmanyah Sans for text, Thmanyah Serif Display
for the display and section titles. The wordmark stays IBM Plex Sans Arabic SemiBold, and commands
stay IBM Plex Mono. Hosted, the page follows the brand guide exactly.

## Alternatives considered

- **Plain HTML/CSS/JS, like the hub (ADR 0007).** No build step and no packages, but the owner asked
  for React, and a page with two languages, tabs, an animated terminal and many repeated cards is
  easier to keep consistent as components with typed copy.
- **Flutter web, reusing the desktop app's theme.** One toolkit for both, but a canvas-rendered page
  is heavy to load, weak for text selection, search engines and accessibility, and its fonts ship as
  downloadable assets, the same Thmanyah problem.
- **Expo / React Native Web**, as the reference project uses. Its value is sharing code with phone
  apps; NASAQ has none, and the owner asked for a plain React web app.
- **Next.js or Astro.** Server rendering and routing are not needed for one static page; Vite builds
  a static `dist/` with far fewer packages.
- **Hosting Thmanyah**: only with written permission from Thmanyah, or with the reference project's
  approach (fonts scrambled into packed files, served from a separate font host to allowed origins,
  unscrambled in the browser), which carries the risk that Thmanyah may not count it as "obfuscated".
  Not done here; the page is not hosted yet (attention item A10).

## Consequences

- `npm test` and `npm run build` in `apps/site` need Node 22.18 or newer (TypeScript strings files are
  imported directly by Node's test runner). CI does not run them yet.
- Anyone without a Thmanyah licence sees the page in IBM Plex, which is also what a hosted copy shows.
- The page states what exists today and labels the rest "Coming", from `status/roadmap.yaml`;
  `src/lib/content.ts` holds those flags and must be updated as items land.
