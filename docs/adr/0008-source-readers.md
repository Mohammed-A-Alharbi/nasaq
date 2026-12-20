# ADR 0008 — Reading sources with Qurra: local first, capabilities not models

**Status:** accepted · 2026-12-20

## Context
Intake (M3) must read the files attached to a task: PDFs, images, and text-like files (Markdown, JSON,
code, config). The plan said what to produce (digests, `SRC` records) but not how each kind is read or which
model reads it. The owner's goals: stay model-independent, use specific models and built-in libraries, and
don't send everything to a cloud model.

## Decision
- Files are read by **Qurra** (readers), described in pipeline.md §5.5. Each kind climbs a ladder:
  built-in extraction (local, free) → local tools such as OCR → a model call, per page or image, only when
  needed and allowed.
- Readers ask for a **capability** (`text`, `ocr`, `vision`, `embed`), never a model. The model registry
  (M1) resolves it to a model the user can reach, local or cloud.
- A per-project `sources.cloud` setting (`never` / `ask` / `allow`, default `ask`) plus a page cap and a
  reading budget decide what may reach a model. `local-only` projects force `never`.
- Every read records its method, model, cost and confidence; low confidence is shown, never hidden.
- Qurra are Hiraf (`readers` in `hirfa.toml`); the three built-in ones ship in `core-readers`.
- Agents read sources through `source_read` / `source_search`, which return extracted text and
  descriptions, so the agent's model needn't be multimodal.
- Build order in M3: text-like files, then PDF text layer, then images, then OCR, then `vision`.

## Alternatives considered
- **Send every file to one multimodal model:** simplest, but ties NASAQ to providers with vision, costs more,
  and sends private files to the cloud by default.
- **A fixed pipeline per file type with no model step:** private and cheap, but scanned pages, charts and UI
  screenshots would be unreadable.
- **Python-only extraction (PyMuPDF, Tesseract bindings) inside the core:** good libraries, but a Python
  runtime in the core breaks the single-binary CLI. They stay available as optional Hiraf.

## Consequences
- The model registry (M1) must record capabilities (`vision`, `embed`), not just prices and limits.
- Gate G0 appears when `sources.cloud = ask`, before any file content leaves the computer.
- PDF text extraction needs a Rust library or a bundled engine; choosing it is part of the M3 PDF item.
