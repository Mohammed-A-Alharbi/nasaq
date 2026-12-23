# ADR 0031: Interface sounds from the OS, and attachments in the terminal session

**Status:** accepted · 2026-12-23

## Context
The owner supplied 16 gentle WAV sounds (brand/sounds/) for moments that matter: a run that needs
the person, a run that finished, a message sent, a key connected. The desktop app and the terminal
session should play the same sounds, the run sounds should play even when no window is open (the run
host is a detached process, ADR 0028), and nothing may be installed or wait for a key. Separately, the
terminal session had no way to attach a file: `nasaq serve` and `nasaq task -a` did, a dropped file
arrived as a path in the text, and Ctrl+V pasted only text.

## Decision
- **Sounds are part of the brand** (`brand/sounds/`) and are embedded in the `nasaq` binary.
- **Played with what the OS has, no audio crate:** `nasaq_platform::sound::play` uses `PlaySoundW`
  (winmm, through `windows-sys`) with `SND_MEMORY | SND_ASYNC | SND_NODEFAULT` on the embedded bytes on
  Windows, and on Linux writes the WAV once to `<data>/cache/sounds/` and starts the first of
  `pw-play`, `paplay`, `aplay`, detached. It returns at once with `played`, `off` or
  `unavailable(reason)`, like `notify::show`. Rejected: `rodio`/`cpal` (a native audio stack, ALSA
  headers to build on Linux, a thread per output) for what the OS already does.
- **Who plays what:** the process that runs a run plays the run sounds where it sends `run_notice`
  (`approval_needed`, `run_complete`, `error`, `warning`, `checkpoint`), through
  `ExecHost::sound`; front ends play only interaction sounds, the desktop app through the engine's
  `sound` command so it needs no audio code of its own, the terminal session directly. A `Player`
  never repeats a sound within 300 ms.
- **One setting:** `sound` (`on`/`off`) beside `notify`: `config.json` for every project,
  `.nasaq/project.toml` `[defaults] sound` for one; the project's wins, `on` when unset.
  `NASAQ_SOUND=off` turns sounds off for a process; tests, benchmarks, CI and the scripts set it.
- **Attachments in the session** become chips above the input from a paste that is only paths to
  files, `@path` words, or Ctrl+V with copied files (arboard's file list) or a picture (arboard's
  `image-data`, encoded with the `png` crate). On send they go through `attach` exactly as `serve`
  does. Ctrl+V prefers text over a picture, because office apps copy a picture with their text.
  `-a/--attach` does the same for `nasaq "…"` and `nasaq -p "…"`.

## Consequences
- The binary grows by the sounds (1.6 MB) and the `png` and `image` crates (pure Rust).
- A Linux computer without PipeWire, PulseAudio or ALSA tools plays nothing, and says so in
  `settings` (`os: unavailable`).
- On Windows the sound plays inside the process, so a command about to exit (`nasaq provider add`)
  waits for it to finish (`sound::finish_before_exit`, at most 2 s).
- `click` and `agent_start` are unused for now.
