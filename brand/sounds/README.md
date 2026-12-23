# NASAQ sounds

Sixteen gentle interface sounds, supplied by the owner on 2026-12-23. Mono, 48 kHz, 16-bit PCM WAV,
7–233 KB each (1.6 MB in all). The `nasaq` binary embeds them (`nasaq_platform::sound`) and plays them
with the OS's own player; front ends ask the engine to play one with `{"cmd":"sound","name":"<id>"}`
(docs/plan/engine-protocol.md, [Sounds](../../docs/plan/engine-protocol.md#sounds); ADR 0031). Keep the
file names: they are the ids.

| Sound | Plays when |
|---|---|
| `accept.wav` | The person allows an action NASAQ asked about |
| `agent_done.wav` | A reply finishes after the request took at least 8 s (quick replies stay quiet) |
| `agent_start.wav` | Not used yet |
| `app_open.wav` | The app or a terminal session opens |
| `approval_needed.wav` | A brick, gate or action waits for the person |
| `checkpoint.wav` | A brick is merged into the run branch |
| `click.wav` | Not used yet |
| `discard.wav` | The person declines an action |
| `error.wav` | A run, delivery or request failed |
| `key_connected.wav` | A provider key is added |
| `rewind.wav` | A saved conversation is resumed |
| `run_complete.wav` | A run is done, or ready to deliver |
| `send.wav` | A message is sent |
| `toggle_off.wav` | A setting is switched off |
| `toggle_on.wav` | A setting is switched on |
| `warning.wav` | A run's budget reaches 80 % or 100 %, a brick is blocked, or code paused the run |

Sounds follow the `sound` setting (`on` or `off`; `nasaq settings set sound off`), and
`NASAQ_SOUND=off` silences one process. Never the same sound twice within 300 ms.
