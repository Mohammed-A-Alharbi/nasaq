//! Desktop notifications with what the OS already has: a toast through Windows PowerShell on
//! Windows, `notify-send` on Linux when it is installed and a desktop session is there. Nothing is
//! installed, nothing waits and nothing asks for a key: [`show`] starts the notifier and returns.
//! No shell is involved: on Windows the title and body travel in PowerShell's environment, never
//! in its script; on Linux they are `notify-send`'s arguments after `--`.

use std::process::{Command, Stdio};

/// What [`show`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Shown {
    /// Handed to the OS's notifier.
    Shown,
    /// Turned off for this process (`NASAQ_NOTIFY=off`).
    Off,
    /// This computer has no notifier NASAQ can use without installing one; why.
    Unavailable(String),
}

impl Shown {
    /// `shown`, `off` or `unavailable` (engine-protocol.md, `run_notice`).
    pub fn name(&self) -> &'static str {
        match self {
            Self::Shown => "shown",
            Self::Off => "off",
            Self::Unavailable(_) => "unavailable",
        }
    }
}

/// Whether `NASAQ_NOTIFY=off` (or `0`, `false`, `no`) turns notifications off for this process.
pub fn off_by_env() -> bool {
    std::env::var("NASAQ_NOTIFY")
        .map(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "off" | "0" | "false" | "no"))
        .unwrap_or(false)
}

/// The Windows PowerShell script of a toast: the text comes from `NASAQ_NOTIFY_TITLE` and
/// `NASAQ_NOTIFY_BODY`, under PowerShell's own app id (registered by Windows), so no app has to be
/// registered first.
pub const TOAST_SCRIPT: &str = "$ErrorActionPreference='Stop';\
[void][Windows.UI.Notifications.ToastNotificationManager,Windows.UI.Notifications,ContentType=WindowsRuntime];\
$x=[Windows.UI.Notifications.ToastNotificationManager]::GetTemplateContent([Windows.UI.Notifications.ToastTemplateType]::ToastText02);\
$t=$x.GetElementsByTagName('text');\
[void]$t.Item(0).AppendChild($x.CreateTextNode($env:NASAQ_NOTIFY_TITLE));\
[void]$t.Item(1).AppendChild($x.CreateTextNode($env:NASAQ_NOTIFY_BODY));\
$n=[Windows.UI.Notifications.ToastNotification]::new($x);\
[Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\\WindowsPowerShell\\v1.0\\powershell.exe').Show($n)";

/// The command that shows a notification here, not started; why not when there's none.
pub fn command(title: &str, body: &str) -> Result<Command, String> {
    let mut cmd = notifier()?;
    if !cfg!(windows) {
        cmd.arg(clip(title, 120)).arg(clip(body, 400));
    }
    cmd.env("NASAQ_NOTIFY_TITLE", clip(title, 120))
        .env("NASAQ_NOTIFY_BODY", clip(body, 400))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    crate::system::quiet(&mut cmd);
    Ok(cmd)
}

#[cfg(windows)]
fn notifier() -> Result<Command, String> {
    let ps = crate::system::which("powershell").ok_or("Windows PowerShell isn't on PATH")?;
    let mut c = Command::new(ps);
    c.args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", TOAST_SCRIPT]);
    Ok(c)
}

#[cfg(not(windows))]
fn notifier() -> Result<Command, String> {
    let desktop = ["DISPLAY", "WAYLAND_DISPLAY", "DBUS_SESSION_BUS_ADDRESS"]
        .iter()
        .any(|v| std::env::var_os(v).is_some_and(|x| !x.is_empty()));
    if !desktop {
        return Err("no desktop session".into());
    }
    let send = crate::system::which("notify-send").ok_or("notify-send isn't installed")?;
    let mut c = Command::new(send);
    // `--` ends the options, so a title starting with `-` is never one.
    c.args(["--app-name=NASAQ", "--"]);
    Ok(c)
}

/// Whether this computer can show a notification, without showing one: `("available", None)`,
/// `("off", None)` (`NASAQ_NOTIFY=off`) or `("unavailable", Some(why))`.
pub fn availability() -> (&'static str, Option<String>) {
    if off_by_env() {
        return ("off", None);
    }
    match notifier() {
        Ok(_) => ("available", None),
        Err(why) => ("unavailable", Some(why.to_string())),
    }
}

/// Shows a notification and returns at once; a notifier that fails never matters to the caller.
pub fn show(title: &str, body: &str) -> Shown {
    if off_by_env() {
        return Shown::Off;
    }
    let mut cmd = match command(title, body) {
        Ok(c) => c,
        Err(why) => return Shown::Unavailable(why),
    };
    match cmd.spawn() {
        Ok(mut child) => {
            // Reaped in the background so it never waits here and never stays a zombie.
            std::thread::spawn(move || {
                let _ = child.wait();
            });
            Shown::Shown
        }
        Err(e) => Shown::Unavailable(format!("the notifier didn't start: {e}")),
    }
}

/// `s`, at most `max` characters, on one line.
fn clip(s: &str, max: usize) -> String {
    let one: String = s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let mut out: String = one.chars().take(max).collect();
    if one.chars().count() > max {
        out.push('…');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    // These tests build the command and never start it: no notification is ever shown.

    #[test]
    fn the_text_travels_in_the_environment_not_the_script() {
        assert!(!TOAST_SCRIPT.contains("NASAQ ·"));
        assert!(TOAST_SCRIPT.contains("$env:NASAQ_NOTIFY_TITLE") && TOAST_SCRIPT.contains("$env:NASAQ_NOTIFY_BODY"));
        if let Ok(cmd) = command("NASAQ · RUN-0001 needs a review", "1.1.1.1 waits; `rm -rf /` stays text") {
            let args: Vec<String> = cmd.get_args().map(|a| a.to_string_lossy().to_string()).collect();
            if cfg!(windows) {
                assert!(!args.iter().any(|a| a.contains("needs a review") || a.contains("rm -rf")), "{args:?}");
            } else {
                let n = args.len();
                assert_eq!(args[n - 3], "--", "{args:?}");
                assert!(args[n - 1].contains("rm -rf"), "plain arguments, no shell: {args:?}");
            }
            let env: Vec<(String, String)> = cmd
                .get_envs()
                .filter_map(|(k, v)| Some((k.to_string_lossy().to_string(), v?.to_string_lossy().to_string())))
                .collect();
            assert!(env.iter().any(|(k, v)| k == "NASAQ_NOTIFY_TITLE" && v.contains("needs a review")), "{env:?}");
        }
    }

    #[test]
    fn text_is_one_short_line() {
        assert_eq!(clip("a\nb", 10), "a b");
        assert_eq!(clip("abcdef", 3), "abc…");
    }

    #[test]
    fn shown_names() {
        assert_eq!(Shown::Shown.name(), "shown");
        assert_eq!(Shown::Unavailable("x".into()).name(), "unavailable");
    }
}
