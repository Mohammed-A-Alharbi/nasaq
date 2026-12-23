//! Interface sounds with what the OS already has (brand/sounds/, ADR 0031): `PlaySoundW` from
//! winmm on Windows, the first of `pw-play`, `paplay` and `aplay` on Linux. The sounds are in the
//! binary; nothing is installed, nothing waits and a failure is never loud: [`play`] starts the
//! sound and returns at once with what happened.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// The sound ids, in the order brand/sounds/README.md lists them.
pub const NAMES: [&str; 16] = [
    "accept",
    "agent_done",
    "agent_start",
    "app_open",
    "approval_needed",
    "checkpoint",
    "click",
    "discard",
    "error",
    "key_connected",
    "rewind",
    "run_complete",
    "send",
    "toggle_off",
    "toggle_on",
    "warning",
];

macro_rules! wav {
    ($name:literal) => {
        ($name, include_bytes!(concat!("../../../brand/sounds/", $name, ".wav")) as &'static [u8])
    };
}

/// Each sound's WAV file, embedded (mono, 48 kHz, 16-bit PCM).
static SOUNDS: [(&str, &[u8]); 16] = [
    wav!("accept"),
    wav!("agent_done"),
    wav!("agent_start"),
    wav!("app_open"),
    wav!("approval_needed"),
    wav!("checkpoint"),
    wav!("click"),
    wav!("discard"),
    wav!("error"),
    wav!("key_connected"),
    wav!("rewind"),
    wav!("run_complete"),
    wav!("send"),
    wav!("toggle_off"),
    wav!("toggle_on"),
    wav!("warning"),
];

/// How soon the same sound may play again through a [`Player`].
pub const REPEAT_GAP: Duration = Duration::from_millis(300);

/// What [`play`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Played {
    /// Handed to the OS to play.
    Played,
    /// Turned off for this process (`NASAQ_SOUND=off`), or by the caller's setting.
    Off,
    /// This computer can't play it without installing something, or the id is unknown; why.
    Unavailable(String),
}

impl Played {
    /// `played`, `off` or `unavailable` (engine-protocol.md, `sound`).
    pub fn name(&self) -> &'static str {
        match self {
            Self::Played => "played",
            Self::Off => "off",
            Self::Unavailable(_) => "unavailable",
        }
    }

    /// Why it was unavailable.
    pub fn reason(&self) -> Option<&str> {
        match self {
            Self::Unavailable(why) => Some(why),
            _ => None,
        }
    }
}

/// Whether `NASAQ_SOUND=off` (or `0`, `false`, `no`) turns sounds off for this process.
pub fn off_by_env() -> bool {
    turns_off(std::env::var("NASAQ_SOUND").ok().as_deref())
}

/// Whether a `NASAQ_SOUND` value turns sounds off.
fn turns_off(value: Option<&str>) -> bool {
    value.is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "off" | "0" | "false" | "no"))
}

/// Whether `name` is one of [`NAMES`].
pub fn known(name: &str) -> bool {
    NAMES.contains(&name)
}

/// The WAV file of sound `name`.
pub fn wav(name: &str) -> Option<(&'static str, &'static [u8])> {
    SOUNDS.iter().find(|(n, _)| *n == name).copied()
}

/// How long sound `name` lasts, from its WAV header (zero when unknown).
pub fn duration(name: &str) -> Duration {
    let Some((_, b)) = wav(name) else { return Duration::ZERO };
    let u16_at = |i: usize| b.get(i..i + 2).map_or(0, |s| u16::from_le_bytes([s[0], s[1]]) as u64);
    let u32_at = |i: usize| b.get(i..i + 4).map_or(0, |s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]) as u64);
    let byte_rate = u32_at(28);
    if byte_rate == 0 || u16_at(22) == 0 {
        return Duration::ZERO;
    }
    let data = b.len().saturating_sub(44) as u64;
    Duration::from_millis(data * 1000 / byte_rate)
}

/// Starts sound `name` and returns at once; a player that fails never matters to the caller.
pub fn play(name: &str) -> Played {
    if off_by_env() {
        return Played::Off;
    }
    match wav(name) {
        Some((n, bytes)) => start(n, bytes),
        None => Played::Unavailable(format!("no sound named `{name}`")),
    }
}

/// Whether this computer can play a sound, without playing one: `("available", None)`, `("off",
/// None)` (`NASAQ_SOUND=off`) or `("unavailable", Some(why))`.
pub fn availability() -> (&'static str, Option<String>) {
    if off_by_env() {
        return ("off", None);
    }
    match player() {
        Ok(_) => ("available", None),
        Err(why) => ("unavailable", Some(why)),
    }
}

/// Waits until a sound that [`play`] just started has played, where it would otherwise stop with
/// this process (Windows plays it inside the process; Linux's player outlives it). For a command
/// about to exit; at most two seconds.
pub fn finish_before_exit(name: &str, played: &Played) {
    if cfg!(windows) && *played == Played::Played {
        std::thread::sleep(duration(name).min(Duration::from_secs(2)));
    }
}

/// Plays sounds, never the same one twice within [`REPEAT_GAP`]. One per session or host.
#[derive(Debug, Default)]
pub struct Player {
    last: Mutex<HashMap<&'static str, Instant>>,
}

impl Player {
    /// A player that has played nothing yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// [`play`], unless `name` played less than [`REPEAT_GAP`] ago (then `Off`).
    pub fn play(&self, name: &str) -> Played {
        let Some((n, _)) = wav(name) else { return play(name) };
        if !self.due(n, Instant::now()) {
            return Played::Off;
        }
        play(n)
    }

    /// Whether `name` may play at `now`, remembering it if so.
    fn due(&self, name: &'static str, now: Instant) -> bool {
        let Ok(mut last) = self.last.lock() else { return true };
        if last.get(name).is_some_and(|t| now.saturating_duration_since(*t) < REPEAT_GAP) {
            return false;
        }
        last.insert(name, now);
        true
    }
}

#[cfg(windows)]
fn player() -> Result<(), String> {
    Ok(())
}

#[cfg(windows)]
fn start(_name: &str, bytes: &'static [u8]) -> Played {
    use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
    // SAFETY: with SND_MEMORY the first argument points at a WAV image, not a string; it is
    // `'static`, so it outlives the asynchronous playback. No module handle is needed.
    let ok = unsafe { PlaySoundW(bytes.as_ptr().cast(), std::ptr::null_mut(), SND_MEMORY | SND_ASYNC | SND_NODEFAULT) };
    if ok != 0 { Played::Played } else { Played::Unavailable("Windows couldn't play the sound".into()) }
}

#[cfg(not(windows))]
const PLAYERS: [&str; 3] = ["pw-play", "paplay", "aplay"];

#[cfg(not(windows))]
fn player() -> Result<std::path::PathBuf, String> {
    let session = ["XDG_RUNTIME_DIR", "PULSE_SERVER", "PIPEWIRE_REMOTE", "DISPLAY", "WAYLAND_DISPLAY"]
        .iter()
        .any(|v| std::env::var_os(v).is_some_and(|x| !x.is_empty()));
    if !session {
        return Err("no desktop or audio session".into());
    }
    PLAYERS
        .iter()
        .find_map(|p| crate::system::which(p))
        .ok_or_else(|| "none of pw-play, paplay or aplay is installed".into())
}

#[cfg(not(windows))]
fn start(name: &str, bytes: &'static [u8]) -> Played {
    use std::process::{Command, Stdio};
    let program = match player() {
        Ok(p) => p,
        Err(why) => return Played::Unavailable(why),
    };
    let file = match cached(name, bytes) {
        Ok(f) => f,
        Err(why) => return Played::Unavailable(why),
    };
    let mut cmd = Command::new(program);
    cmd.arg(file).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    match cmd.spawn() {
        Ok(mut child) => {
            // Reaped in the background so it never waits here and never stays a zombie.
            std::thread::spawn(move || {
                let _ = child.wait();
            });
            Played::Played
        }
        Err(e) => Played::Unavailable(format!("the player didn't start: {e}")),
    }
}

/// `<data dir>/cache/sounds/<name>.wav`, written once (atomically) for players that read files.
#[cfg(not(windows))]
fn cached(name: &str, bytes: &[u8]) -> Result<std::path::PathBuf, String> {
    let dir = crate::paths::data_dir().map_err(|e| e.to_string())?.join("cache").join("sounds");
    let file = dir.join(format!("{name}.wav"));
    if std::fs::metadata(&file).is_ok_and(|m| m.len() == bytes.len() as u64) {
        return Ok(file);
    }
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let tmp = dir.join(format!(".{name}.wav.{}.tmp", std::process::id()));
    std::fs::write(&tmp, bytes).map_err(|e| format!("{}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, &file).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("{}: {e}", file.display())
    })?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Nothing here plays a sound: `play` is only called with an unknown id or with sounds off.

    #[test]
    fn every_sound_is_embedded_as_wav() {
        for n in NAMES {
            let (_, b) = wav(n).unwrap_or_else(|| panic!("{n} is embedded"));
            assert_eq!(&b[..4], b"RIFF", "{n}");
            assert_eq!(&b[8..12], b"WAVE", "{n}");
            assert!(duration(n) > Duration::ZERO, "{n}");
        }
        assert!(duration("click") < Duration::from_millis(200));
        assert!(!known("beep") && known("send"));
    }

    #[test]
    fn unknown_ids_are_unavailable_and_say_why() {
        if off_by_env() {
            assert_eq!(play("beep"), Played::Off);
        } else {
            let p = play("beep");
            assert_eq!(p.name(), "unavailable");
            assert!(p.reason().is_some_and(|r| r.contains("beep")));
        }
        assert_eq!(Player::new().play("beep").name(), play("beep").name());
    }

    #[test]
    fn the_same_sound_waits_its_gap() {
        let p = Player::new();
        let t = Instant::now();
        assert!(p.due("send", t));
        assert!(!p.due("send", t + Duration::from_millis(100)), "too soon");
        assert!(p.due("error", t + Duration::from_millis(100)), "another sound may play");
        assert!(p.due("send", t + Duration::from_millis(350)));
    }

    #[test]
    fn the_environment_turns_sounds_off() {
        for v in ["off", "0", "false", "no", " OFF "] {
            assert!(turns_off(Some(v)), "{v}");
        }
        assert!(!turns_off(None) && !turns_off(Some("on")) && !turns_off(Some("")));
    }

    #[test]
    fn names_say_what_happened() {
        assert_eq!(Played::Played.name(), "played");
        assert_eq!(Played::Off.reason(), None);
        assert_eq!(Played::Unavailable("x".into()).reason(), Some("x"));
    }
}
