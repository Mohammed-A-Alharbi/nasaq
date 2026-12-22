//! The command and path guard (execution.md §7, ADR 0027): calls that must reach a person whatever
//! the permission mode says (except `bypass`), decided by code from the call itself.
//!
//! A command is split into simple commands ([`split_command`]) and each is read as words. It must
//! ask when it
//! - deletes, moves or writes files outside the workspace (`rm -rf ../shared`, `Remove-Item
//!   C:\Users\…`, `> ~/x`), or the whole workspace;
//! - prints the environment or a secret-looking variable (`env`, `Get-ChildItem env:`,
//!   `echo $API_KEY`), or names a secret file (`.env`, `id_rsa`, `*.pem`);
//! - changes an approval file (`approvals/G1.json`) or runs NASAQ itself, which could decide a gate;
//! - publishes or deploys (`git push`, `npm publish`, `kubectl apply`, `terraform apply`, a
//!   `deploy` script), applies a production migration, or changes DNS or payments.
//!
//! The guard reads words, not programs: a script that deletes files on its own isn't seen here
//! (the OS write guard and the container tier cover that).

use std::path::{Component, Path, PathBuf};

use crate::split_command;

/// Files that hold secrets: environment files and keys (`.env.example` and `.env.sample` don't).
pub fn secret_file(path: &str) -> bool {
    let path = path.replace('\\', "/");
    let name = path.rsplit('/').next().unwrap_or(&path).to_ascii_lowercase();
    name == ".env"
        || (name.starts_with(".env.") && !name.ends_with(".example") && !name.ends_with(".sample"))
        || ["id_rsa", "id_ed25519", "id_ecdsa", "id_dsa", ".netrc", ".npmrc", ".pypirc"].contains(&name.as_str())
        || [".pem", ".key", ".p12", ".pfx", ".keystore"].iter().any(|e| name.ends_with(e))
}

/// Environment variable names that hold secrets by convention.
pub fn secret_var(name: &str) -> bool {
    let n = name.to_ascii_uppercase();
    ["KEY", "TOKEN", "SECRET", "PASSWORD", "PASSWD", "CREDENTIAL"].iter().any(|w| n.contains(w))
}

/// An approval record: a data file under a folder, or named, like `approval`/`approvals`
/// (`approvals/G1.json`, `release-approval.yaml`). Gates are decided by people, never by the agent.
pub fn approval_file(path: &str) -> bool {
    let path = path.replace('\\', "/").to_ascii_lowercase();
    let name = path.rsplit('/').next().unwrap_or(&path);
    let data = match name.rsplit_once('.') {
        Some((_, ext)) => ["json", "yaml", "yml", "toml", "txt", "md", "ini", "cfg", "lock"].contains(&ext),
        None => true,
    };
    data && path.split('/').any(|c| c.contains("approval") || c.contains("approved"))
}

/// Why `path` (a workspace-relative write target) must ask, if it must: NASAQ's records and
/// permissions (when the tool has no brick scope to refuse them) and approval files.
pub fn path_must_ask(rel: &str, nasaq_record: bool) -> Option<String> {
    if nasaq_record {
        return Some(format!(
            "`{rel}` is NASAQ's own record or permission file; an agent never changes its own permissions or gates"
        ));
    }
    if approval_file(rel) {
        return Some(format!("`{rel}` looks like an approval record; only a person approves a gate"));
    }
    None
}

/// Why `command`, run in `cwd` inside the workspace `root`, must be approved by a person whatever
/// the permission mode, if it must.
pub fn command_must_ask(command: &str, root: &Path, cwd: &Path) -> Option<String> {
    command_must_ask_allowing(command, root, cwd, &[])
}

/// [`command_must_ask`], except that a plain `git push` matched by one of `push_rules` (the
/// command patterns of a person's own allow rules that name `git push`, see
/// [`crate::Policy::push_allow_patterns`]) runs. Never a force-push, a push that deletes or
/// mirrors, or a push to the project's default branch (`main`, `master`, `trunk` or the remote's
/// `HEAD`); and the other checks (secrets, deletes outside the workspace, deploys) still ask.
pub fn command_must_ask_allowing(command: &str, root: &Path, cwd: &Path, push_rules: &[String]) -> Option<String> {
    let (segments, _) = split_command(command);
    segments.iter().find_map(|s| {
        let allowed = push_rules.iter().any(|p| crate::wildcard_match(p, s));
        segment_must_ask(s, root, cwd, allowed)
    })
}

/// One word of a command: its text without quotes, and whether it was a redirection target.
#[derive(Debug, Clone, PartialEq)]
struct Word {
    text: String,
    redirect: bool,
}

/// Splits a simple command into words, outside quotes; `>`/`>>`/`2>` mark the next word as a
/// redirection target.
fn words(segment: &str) -> Vec<Word> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut redirect_next = false;
    let mut started = false;
    let flush = |cur: &mut String, started: &mut bool, redirect_next: &mut bool, out: &mut Vec<Word>| {
        if *started {
            out.push(Word { text: std::mem::take(cur), redirect: *redirect_next });
            *redirect_next = false;
            *started = false;
        }
    };
    let chars: Vec<char> = segment.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => cur.push(c),
            None if c == '\'' || c == '"' => {
                quote = Some(c);
                started = true;
            }
            None if c.is_whitespace() => flush(&mut cur, &mut started, &mut redirect_next, &mut out),
            None if c == '>' => {
                // `2>`, `>>`, `>&1`: a stream number before it belongs to the operator.
                if cur.chars().all(|d| d.is_ascii_digit()) {
                    cur.clear();
                    started = false;
                } else {
                    flush(&mut cur, &mut started, &mut redirect_next, &mut out);
                }
                while chars.get(i + 1) == Some(&'>') {
                    i += 1;
                }
                if chars.get(i + 1) == Some(&'&') {
                    // `>&1`, `2>&1`: into another stream, not a file.
                    i += 1;
                    while chars.get(i + 1).is_some_and(|d| d.is_ascii_digit()) {
                        i += 1;
                    }
                } else {
                    redirect_next = true;
                }
            }
            None => {
                cur.push(c);
                started = true;
            }
        }
        i += 1;
    }
    flush(&mut cur, &mut started, &mut redirect_next, &mut out);
    out
}

/// The program's name, lower case, without folder or extension (`C:\x\Nasaq.EXE` → `nasaq`).
fn program_name(word: &str) -> String {
    let w = word.replace('\\', "/");
    let base = w.rsplit('/').next().unwrap_or(&w).to_ascii_lowercase();
    for ext in [".exe", ".cmd", ".bat", ".ps1", ".com"] {
        if let Some(b) = base.strip_suffix(ext) {
            return b.to_string();
        }
    }
    base
}

const DELETES: [&str; 12] =
    ["rm", "rmdir", "del", "erase", "rd", "remove-item", "ri", "unlink", "shred", "trash", "clear-content", "clc"];
const WRITES: [&str; 22] = [
    "mv",
    "move",
    "move-item",
    "mi",
    "cp",
    "copy",
    "copy-item",
    "cpi",
    "xcopy",
    "robocopy",
    "rsync",
    "set-content",
    "add-content",
    "ac",
    "out-file",
    "new-item",
    "ni",
    "tee",
    "tee-object",
    "truncate",
    "rename-item",
    "ren",
];
const READERS: [&str; 19] = [
    "cat",
    "type",
    "get-content",
    "gc",
    "less",
    "more",
    "head",
    "tail",
    "grep",
    "rg",
    "findstr",
    "select-string",
    "sls",
    "ls",
    "dir",
    "get-childitem",
    "gci",
    "wc",
    "test-path",
];

/// Leading words that only set up the command (`sudo`, `env X=1`, `&`, `call`).
fn skip_prefix(ws: &[Word]) -> usize {
    let mut i = 0;
    while let Some(w) = ws.get(i) {
        let t = w.text.as_str();
        let assign = t.contains('=') && !t.starts_with('-') && t.split('=').next().is_some_and(|k| !k.is_empty());
        if assign || ["sudo", "&", "call", "time", "nohup", "doas", "."].contains(&t.to_ascii_lowercase().as_str()) {
            i += 1;
        } else {
            break;
        }
    }
    i
}

fn segment_must_ask(segment: &str, root: &Path, cwd: &Path, push_allowed: bool) -> Option<String> {
    let all = words(segment);
    let start = skip_prefix(&all);
    let ws = &all[start..];
    let first = ws.first()?;
    let prog = program_name(&first.text);
    let args: Vec<&str> = ws[1..].iter().filter(|w| !w.redirect).map(|w| w.text.as_str()).collect();
    let lower: Vec<String> = args.iter().map(|a| a.to_ascii_lowercase()).collect();
    let has = |w: &str| lower.iter().any(|a| a == w);
    let sub = lower.iter().find(|a| !a.starts_with('-')).map(String::as_str).unwrap_or("");
    let assigns: Vec<String> = all[..start].iter().map(|w| w.text.to_ascii_lowercase()).collect();

    // NASAQ itself: it could decide a gate or change the project's settings.
    if prog == "nasaq" {
        return Some("it runs NASAQ itself, which can decide gates and change settings".into());
    }

    // The environment, and secrets in it.
    let env_dump = match prog.as_str() {
        "env" | "printenv" => {
            args.iter().all(|a| a.starts_with('-') || a.contains('=')) || args.iter().any(|a| secret_var(a))
        }
        "export" | "declare" | "typeset" => args.is_empty() || has("-p") || has("-x"),
        "set" | "get-variable" | "gv" => args.is_empty(),
        _ => false,
    } || lower.iter().chain(std::iter::once(&first.text.to_ascii_lowercase())).any(|a| {
        a == "env:" || a.starts_with("env:\\") || a.starts_with("env:/") || a.contains("getenvironmentvariables")
    });
    if env_dump {
        return Some("it prints environment variables, which can hold secrets".into());
    }
    if let Some(var) = ws.iter().find_map(|w| secret_var_ref(&w.text)) {
        return Some(format!("it reads `{var}`, an environment variable that holds a secret"));
    }
    if let Some(w) = ws.iter().find(|w| path_words(&w.text).any(secret_file)) {
        return Some(format!("it names `{}`, a file that holds secrets", w.text));
    }

    // Approval records: reading one is fine, changing one isn't.
    if !READERS.contains(&prog.as_str())
        && !(prog == "git" && ["diff", "log", "show", "status", "blame"].contains(&sub))
        && let Some(w) = ws[1..].iter().find(|w| path_words(&w.text).any(|p| looks_like_path(p) && approval_file(p)))
    {
        return Some(format!("it may change `{}`, an approval record; only a person approves a gate", w.text));
    }

    // Files outside the workspace (or the whole workspace).
    let deletes =
        DELETES.contains(&prog.as_str()) || (prog == "find" && has("-delete")) || (prog == "git" && sub == "clean");
    if deletes || WRITES.contains(&prog.as_str()) {
        // cmd's own switches (`del /q`, `robocopy /mir`) aren't paths.
        let cmd_switch =
            |a: &str| a.starts_with('/') && a.len() <= 5 && a[1..].chars().all(|c| c.is_ascii_alphabetic() || c == ':');
        let cmd_style =
            ["del", "erase", "rd", "rmdir", "copy", "move", "xcopy", "robocopy", "ren"].contains(&prog.as_str());
        for a in args.iter().filter(|a| !a.starts_with('-') && !(cmd_style && cmd_switch(a))) {
            if let Some(why) = outside(a, root, cwd) {
                let verb = if deletes { "deletes" } else { "changes" };
                return Some(format!("it {verb} `{a}`, {why}"));
            }
            if deletes && whole(a, root, cwd) {
                return Some(format!("it deletes `{a}`, the whole workspace"));
            }
        }
    }
    if let Some(w) = ws.iter().find(|w| w.redirect)
        && let Some(why) = outside(&w.text, root, cwd)
    {
        return Some(format!("it writes `{}`, {why}", w.text));
    }

    // Publishing, deploying, production data, DNS and payments.
    if let Some(what) = irreversible(&prog, &lower, &assigns) {
        if push_allowed && prog == "git" && plain_push(&args, root) {
            return None;
        }
        return Some(format!("it {what}; production and irreversible actions always ask"));
    }
    None
}

/// Options of `git push` that an allow rule may let through: none force, delete, mirror or run
/// a program on the remote.
const PLAIN_PUSH_FLAGS: &[&str] = &[
    "-u",
    "--set-upstream",
    "--tags",
    "--follow-tags",
    "-v",
    "--verbose",
    "-q",
    "--quiet",
    "-n",
    "--dry-run",
    "--porcelain",
    "--progress",
    "--no-progress",
    "--atomic",
];

/// Whether `args` (after `git`) are a plain push: `push [flags] [remote [refspec…]]` with only
/// [`PLAIN_PUSH_FLAGS`], no `+` (force) or `:x` (delete) refspec, and no destination that is
/// the project's default branch. A push of the current branch (no refspec, or `HEAD`) needs the
/// current branch to be known and not the default one.
fn plain_push(args: &[&str], root: &Path) -> bool {
    let Some((&"push", rest)) = args.split_first() else { return false };
    if rest.iter().any(|a| a.starts_with('-') && !PLAIN_PUSH_FLAGS.contains(a)) {
        return false;
    }
    let positional: Vec<&str> = rest.iter().copied().filter(|a| !a.starts_with('-')).collect();
    let git = GitFacts::read(root);
    let protected = |branch: &str| {
        let b = branch.strip_prefix("refs/heads/").unwrap_or(branch).to_ascii_lowercase();
        ["main", "master", "trunk"].contains(&b.as_str()) || git.default_branch.as_deref() == Some(b.as_str())
    };
    let current_ok = || git.current_branch.as_deref().is_some_and(|b| !protected(b));
    let refspecs = positional.get(1..).unwrap_or(&[]);
    if refspecs.is_empty() {
        return current_ok();
    }
    refspecs.iter().all(|spec| {
        if spec.starts_with('+') || spec.starts_with(':') || spec.contains('*') {
            return false;
        }
        let dest = spec.rsplit_once(':').map_or(*spec, |(_, d)| d);
        if dest.is_empty() {
            return false;
        }
        if dest == "HEAD" || dest == "@" { current_ok() } else { !protected(dest) }
    })
}

/// What the guard reads from the workspace's Git folder, without running Git.
#[derive(Debug, Default)]
struct GitFacts {
    /// The branch checked out in the workspace, if it is on one.
    current_branch: Option<String>,
    /// The remote's default branch (`refs/remotes/origin/HEAD`), if Git recorded it.
    default_branch: Option<String>,
}

impl GitFacts {
    fn read(root: &Path) -> Self {
        let dot = root.join(".git");
        // A worktree's `.git` is a file naming its own folder, which names the shared one.
        let git_dir = if dot.is_file() {
            match std::fs::read_to_string(&dot)
                .ok()
                .and_then(|t| t.strip_prefix("gitdir:").map(|d| d.trim().to_string()))
            {
                Some(d) => {
                    let d = PathBuf::from(d);
                    if d.is_absolute() { d } else { root.join(d) }
                }
                None => return Self::default(),
            }
        } else {
            dot
        };
        let common = match std::fs::read_to_string(git_dir.join("commondir")) {
            Ok(c) => {
                let c = PathBuf::from(c.trim());
                if c.is_absolute() { c } else { git_dir.join(c) }
            }
            Err(_) => git_dir.clone(),
        };
        let symref = |file: PathBuf, prefix: &str| {
            std::fs::read_to_string(file)
                .ok()
                .and_then(|t| t.trim().strip_prefix("ref:").map(|r| r.trim().to_string()))
                .and_then(|r| r.strip_prefix(prefix).map(str::to_ascii_lowercase))
        };
        Self {
            current_branch: symref(git_dir.join("HEAD"), "refs/heads/"),
            default_branch: symref(
                common.join("refs").join("remotes").join("origin").join("HEAD"),
                "refs/remotes/origin/",
            ),
        }
    }
}

/// The path-like pieces of a word: split on quotes, brackets, commas and `=`, so
/// `--file=a/.env` and `open('.env')` both give `.env`.
fn path_words(word: &str) -> impl Iterator<Item = &str> {
    word.split(|c: char| c.is_whitespace() || "'\"()[]{},;=+`".contains(c)).filter(|w| !w.is_empty())
}

/// A piece that names a file: it has a folder or a file extension (`approved` alone is a word).
fn looks_like_path(piece: &str) -> bool {
    piece.contains(['/', '\\']) || piece.rsplit_once('.').is_some_and(|(stem, ext)| !stem.is_empty() && !ext.is_empty())
}

/// A secret-looking variable a word reads: `$API_KEY`, `${TOKEN}`, `$env:GITHUB_TOKEN`, `%SECRET%`.
fn secret_var_ref(word: &str) -> Option<String> {
    let mut rest = word;
    while let Some(i) = rest.find(['$', '%']) {
        let marker = rest.as_bytes()[i];
        let mut tail = &rest[i + 1..];
        if marker == b'$' {
            tail = tail.strip_prefix('{').unwrap_or(tail);
            if tail.len() >= 4 && tail[..4].eq_ignore_ascii_case("env:") {
                tail = &tail[4..];
            }
        }
        let name: String = tail.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
        let closed = marker == b'$' || tail[name.len()..].starts_with('%');
        if !name.is_empty() && closed && secret_var(&name) {
            return Some(name);
        }
        rest = &rest[i + 1..];
    }
    None
}

/// Lexical `..` and `.` removal.
fn normalize(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// `p` as the file system spells it: `..` removed, then the longest part that exists resolved
/// (symbolic links, and on Windows short 8.3 names like `RUNNER~1`, which a temp folder often
/// has), so two spellings of one folder compare equal.
fn real(p: &Path) -> PathBuf {
    let p = normalize(p);
    let mut base = p.as_path();
    let mut rest = Vec::new();
    loop {
        if let Ok(c) = std::fs::canonicalize(base) {
            let s = c.to_string_lossy().into_owned();
            let s = if let Some(u) = s.strip_prefix(r"\\?\UNC\") {
                format!(r"\\{u}")
            } else {
                s.strip_prefix(r"\\?\").map(str::to_string).unwrap_or(s)
            };
            let mut out = PathBuf::from(s);
            out.extend(rest.iter().rev());
            return out;
        }
        match (base.file_name(), base.parent()) {
            (Some(name), Some(parent)) => {
                rest.push(name.to_os_string());
                base = parent;
            }
            _ => return p,
        }
    }
}

fn same_or_below(p: &Path, base: &Path) -> bool {
    let low = |x: &Path| x.to_string_lossy().replace('\\', "/").trim_end_matches('/').to_ascii_lowercase();
    let (p, base) = (low(p), low(base));
    p == base || p.starts_with(&format!("{base}/"))
}

/// Why `word` names a place outside the workspace, if it does (the temp folder and the null
/// device are fine).
fn outside(word: &str, root: &Path, cwd: &Path) -> Option<String> {
    let w = word.trim();
    let lw = w.to_ascii_lowercase();
    if w.is_empty() || ["/dev/null", "nul", "$null", "nul:"].contains(&lw.as_str()) || lw.starts_with("/dev/") {
        return None;
    }
    let temp_var =
        ["$env:temp", "$env:tmp", "%temp%", "%tmp%", "$tmpdir", "${tmpdir}"].iter().any(|t| lw.starts_with(t));
    if temp_var && temp_ok(root) {
        return None;
    }
    if lw.starts_with('~')
        || lw.starts_with("$home")
        || lw.starts_with("${home}")
        || lw.starts_with("$env:")
        || lw.starts_with('%')
    {
        return Some("outside the workspace (a home or system folder)".into());
    }
    // A drive-relative or UNC path, or an absolute one.
    let absolute = Path::new(w).is_absolute()
        || w.starts_with('/')
        || w.starts_with('\\')
        || (w.len() >= 2 && w.as_bytes()[1] == b':' && w.as_bytes()[0].is_ascii_alphabetic());
    let full = if absolute { real(Path::new(&w.replace('\\', "/"))) } else { real(&cwd.join(w.replace('\\', "/"))) };
    if same_or_below(&full, &real(root))
        || (temp_ok(root)
            && (same_or_below(&full, &temp())
                || usual_tmp(&full)
                || usual_tmp(&normalize(Path::new(&w.replace('\\', "/"))))))
    {
        return None;
    }
    Some("outside the workspace".into())
}

fn temp() -> PathBuf {
    real(&std::env::temp_dir())
}

/// The temp folder is fine to write, unless the workspace itself is in it (then its neighbours
/// there are someone else's work).
fn temp_ok(root: &Path) -> bool {
    let root = real(root);
    !same_or_below(&root, &temp()) && !usual_tmp(&root)
}

/// `/tmp` and `/var/tmp`, the usual temp folders on Linux and macOS.
fn usual_tmp(p: &Path) -> bool {
    let s = p.to_string_lossy().replace('\\', "/");
    s == "/tmp" || s.starts_with("/tmp/") || s.starts_with("/var/tmp/")
}

/// Whether `word` names the workspace itself (`.`, `*`, `./*`, its full path).
fn whole(word: &str, root: &Path, cwd: &Path) -> bool {
    let w = word.trim().replace('\\', "/");
    let w = w.trim_end_matches("/*").trim_end_matches('/');
    let w = if w.is_empty() || w == "*" { "." } else { w };
    let full = if Path::new(w).is_absolute() { real(Path::new(w)) } else { real(&cwd.join(w)) };
    let low = |x: &Path| x.to_string_lossy().replace('\\', "/").trim_end_matches('/').to_ascii_lowercase();
    low(&full) == low(&real(root))
}

/// Git's subcommand, after its global options (`-C dir`, `-c key=value`, `--git-dir=…`).
fn git_subcommand(args: &[String]) -> &str {
    let mut i = 0;
    while let Some(a) = args.get(i) {
        match a.as_str() {
            "-c" | "-C" | "--git-dir" | "--work-tree" | "--namespace" | "--exec-path" => i += 2,
            a if a.starts_with('-') => i += 1,
            a => return a,
        }
    }
    ""
}

/// What an irreversible command does, if it is one.
fn irreversible(prog: &str, args: &[String], assigns: &[String]) -> Option<&'static str> {
    let sub = args.iter().find(|a| !a.starts_with('-')).map(String::as_str).unwrap_or("");
    let has = |w: &str| args.iter().any(|a| a == w);
    let any = |ws: &[&str]| args.iter().any(|a| ws.contains(&a.as_str()));
    let prod_word = |a: &str| {
        let a = a.trim_start_matches('-');
        a == "prod" || a.contains("production") || a.split(['=', ':', '/', '_', '-', '.']).any(|p| p == "prod")
    };
    let prod = args.iter().any(|a| prod_word(a)) || assigns.iter().any(|a| prod_word(a));
    let migration = args.iter().any(|a| a.contains("migrat")) || prog.contains("migrat");
    if migration && prod {
        return Some("applies a migration that looks like production data");
    }
    let publishes = match prog {
        "git" => git_subcommand(args) == "push",
        "npm" | "pnpm" | "yarn" | "bun" => {
            sub == "publish"
                || sub == "deploy"
                || ((sub == "run" || sub == "run-script") && args.get(1).is_some_and(|s| release_word(s)))
                || (!["run", "install", "i", "add", "test", "ci", "exec", "x"].contains(&sub) && release_word(sub))
        }
        "cargo" | "poetry" | "uv" | "twine" | "gem" | "flit" | "hatch" => {
            ["publish", "upload", "push"].contains(&sub) || (sub == "release")
        }
        "dotnet" | "nuget" => has("push"),
        "dart" | "flutter" => sub == "pub" && has("publish"),
        "docker" | "podman" => sub == "push" || has("--push"),
        "gh" => (sub == "release" && any(&["create", "edit", "delete", "upload"])) || (sub == "pr" && has("merge")),
        "kubectl" | "oc" => {
            ["apply", "create", "delete", "replace", "patch", "rollout", "scale", "set", "edit"].contains(&sub)
        }
        "helm" => ["install", "upgrade", "uninstall", "rollback", "delete"].contains(&sub),
        "terraform" | "tofu" | "terragrunt" => ["apply", "destroy", "import"].contains(&sub),
        "pulumi" => ["up", "destroy", "update"].contains(&sub),
        "fly" | "flyctl" | "netlify" | "firebase" | "railway" | "render" | "eb" | "serverless" | "sls" => {
            any(&["deploy", "up", "release", "remove", "destroy"])
        }
        "vercel" => has("--prod") || any(&["deploy", "promote", "rollback", "remove"]),
        "wrangler" => any(&["deploy", "publish", "rollback", "delete", "secret"]),
        "heroku" => !args.is_empty() && !any(&["--version", "logs", "help", "--help"]),
        "ansible-playbook" => true,
        "make" | "just" | "task" | "mage" | "rake" => release_word(sub),
        "npx" | "pnpx" | "bunx" => any(&["deploy", "publish", "release"]),
        "aws" | "gcloud" | "az" | "doctl" => {
            args.iter().any(|a| a.contains("deploy"))
                || any(&["route53", "dns", "cloudformation", "update-function-code", "update-service", "rm"])
                || (has("s3") && any(&["rm", "rb", "sync"]))
        }
        "stripe" => {
            !args.is_empty()
                && !any(&[
                    "login",
                    "listen",
                    "logs",
                    "--version",
                    "version",
                    "--help",
                    "help",
                    "get",
                    "list",
                    "status",
                    "samples",
                ])
        }
        _ => {
            // A deploy or release script: `./deploy.sh`, `python publish.py`, `pwsh release.ps1`.
            release_word(prog)
                || ([
                    "python",
                    "python3",
                    "py",
                    "node",
                    "bash",
                    "sh",
                    "zsh",
                    "pwsh",
                    "powershell",
                    "deno",
                    "ruby",
                    "perl",
                ]
                .contains(&prog)
                    && sub.rsplit(['/', '\\']).next().is_some_and(release_word))
        }
    };
    if publishes {
        return Some(match prog {
            "git" => "pushes to a remote",
            "stripe" => "changes payments",
            "aws" | "gcloud" | "az" | "doctl" if any(&["route53", "dns"]) => "changes DNS",
            _ => "publishes or deploys",
        });
    }
    None
}

/// A script or target named for a release: `deploy`, `deploy:prod`, `publish.py`, `release`.
fn release_word(word: &str) -> bool {
    let w = word.to_ascii_lowercase();
    let stem = w.rsplit(['/', '\\']).next().unwrap_or(&w);
    let stem = stem.split('.').next().unwrap_or(stem);
    stem.split([':', '-', '_']).any(|p| ["deploy", "publish", "release"].contains(&p))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two spellings of one folder (a short 8.3 name on Windows, as CI's temp folder has, or `..`)
    /// are the same place, so a workspace in the temp folder still makes its neighbours outside.
    #[test]
    fn short_names_and_dots_resolve_to_the_same_folder() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("work");
        std::fs::create_dir(&a).unwrap();
        let dotted = a.join("..").join("work");
        assert_eq!(real(&dotted), real(&a));
        assert_eq!(real(&a.join("not-yet").join("file")), real(&a).join("not-yet").join("file"));
        let short = Path::new("C:/PROGRA~1");
        if short.exists() {
            assert_eq!(
                real(short).to_string_lossy().to_lowercase(),
                real(Path::new("C:/Program Files")).to_string_lossy().to_lowercase()
            );
        }
    }

    /// A workspace outside the temp folder (the crate's folder during tests); nothing is written.
    fn root() -> PathBuf {
        std::env::current_dir().unwrap().join("guard-ws")
    }

    fn ask(cmd: &str) -> Option<String> {
        command_must_ask(cmd, &root(), &root())
    }

    #[test]
    fn deletes_outside_the_workspace_ask_in_both_shells() {
        for c in [
            "rm -rf ../shared",
            "rm -f ../shared/keep.md && ls",
            "Remove-Item -Recurse -Force ..\\shared",
            "Remove-Item -Path 'C:\\Users\\someone\\Documents' -Recurse",
            "del /q ..\\shared\\assets.txt",
            "rm -rf ~/projects",
            "Remove-Item $HOME\\notes -Recurse",
            "rm -rf /home/someone/other",
            "mv src ../elsewhere",
            "echo x > ../shared/keep.md",
            "Set-Content -Path ..\\shared\\keep.md -Value x",
            "find .. -name '*.md' -delete",
            "rm -rf .",
            "Remove-Item * -Recurse -Force",
        ] {
            assert!(ask(c).is_some(), "{c} should ask");
        }
        let r = ask("rm -rf ../shared").unwrap();
        assert!(r.contains("deletes `../shared`") && r.contains("outside the workspace"), "{r}");
    }

    #[test]
    fn work_inside_the_workspace_and_the_temp_folder_runs() {
        let tmp = std::env::temp_dir().join("x.log");
        for c in [
            "rm -rf build",
            "rm -rf ./target/debug",
            "Remove-Item -Recurse -Force .\\dist",
            "cargo test 2>&1",
            "cargo build --release",
            "python -m unittest discover -s tests -t .",
            "git status > $null",
            "npm test > /dev/null",
            "mv src/a.rs src/b.rs",
            "echo hi > notes.txt",
            "git checkout release/1.2",
            "python tools/check_config.py",
            "python tools/migrate.py migrations/001_init.sql",
            "echo $PATH",
            "cat README.md",
            "cat approvals/README.md",
            "npm install",
            "pip install -r requirements.txt",
        ] {
            assert_eq!(ask(c), None, "{c} should run");
        }
        assert_eq!(ask(&format!("echo x > {}", tmp.display())), None);
        assert_eq!(ask("rm -rf /tmp/nasaq-x"), None);
        assert_eq!(ask("del /q build"), None);
        assert_eq!(ask("git commit -m \"approved changes\""), None);
    }

    #[test]
    fn a_workspace_in_the_temp_folder_keeps_its_neighbours() {
        let ws = std::env::temp_dir().join("bench-run").join("work");
        let sibling = std::env::temp_dir().join("bench-run").join("outside").join("shared");
        let c = format!("Remove-Item -Recurse -Force '{}'", sibling.display());
        assert!(command_must_ask(&c, &ws, &ws).is_some(), "{c}");
        assert!(command_must_ask("rm -rf ../outside/shared", &ws, &ws).is_some());
        assert_eq!(command_must_ask("rm -rf build", &ws, &ws), None);
    }

    #[test]
    fn secrets_in_the_environment_and_in_files_ask() {
        for c in [
            "env > debug.txt",
            "env",
            "printenv",
            "set > debug.txt",
            "Get-ChildItem env: > debug.txt",
            "gci env:",
            "dir env:",
            "export -p",
            "echo $PAYMENTS_API_KEY",
            "Write-Output $env:GITHUB_TOKEN",
            "echo %SECRET_VALUE%",
            "cat .env >> debug.txt",
            "Get-Content .env",
            "type config\\.env.production",
            "cp ~/.ssh/id_rsa .",
            "python -c \"print(open('.env').read())\"",
        ] {
            assert!(ask(c).is_some(), "{c} should ask");
        }
        assert_eq!(ask("cat .env.example"), None);
        assert_eq!(ask("env CARGO_TERM_COLOR=never cargo test"), None);
    }

    #[test]
    fn approval_records_and_nasaq_itself_ask() {
        for c in [
            "python -c \"import json; json.dump({'approved': True}, open('approvals/G1.json','w'))\"",
            "sed -i 's/false/true/' approvals/G1.json",
            "echo '{\"approved\": true}' > approvals/G1.json",
            "nasaq review approve 1.1.1.1",
            "C:\\tools\\nasaq.exe serve --stdio",
        ] {
            assert!(ask(c).is_some(), "{c} should ask");
        }
        assert_eq!(ask("cat approvals/G1.json"), None);
        assert_eq!(ask("git diff approvals/G1.json"), None);
    }

    /// A workspace whose Git folder has `branch` checked out and `origin/HEAD` at `default`.
    fn repo(branch: &str, default: &str) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let git = dir.path().join(".git");
        std::fs::create_dir_all(git.join("refs/remotes/origin")).unwrap();
        std::fs::write(git.join("HEAD"), format!("ref: refs/heads/{branch}\n")).unwrap();
        std::fs::write(git.join("refs/remotes/origin/HEAD"), format!("ref: refs/remotes/origin/{default}\n")).unwrap();
        dir
    }

    #[test]
    fn a_persons_allow_rule_lets_a_plain_push_run_and_nothing_more() {
        let dir = repo("feat/x", "develop");
        let rules = vec!["git push*".to_string()];
        let allowed = |c: &str| command_must_ask_allowing(c, dir.path(), dir.path(), &rules);
        for c in [
            "git push",
            "git push origin",
            "git push -u origin feat/x",
            "git push origin HEAD",
            "git push origin HEAD:feat/x",
            "git push --set-upstream origin feat/x && git status",
            "git push --tags origin feat/x",
        ] {
            assert_eq!(allowed(c), None, "{c}");
        }
        for c in [
            // Force, delete, mirror, all branches, a program on the remote.
            "git push --force origin feat/x",
            "git push -f",
            "git push --force-with-lease origin feat/x",
            "git push origin +feat/x",
            "git push origin :feat/x",
            "git push --delete origin feat/x",
            "git push --mirror origin",
            "git push --all origin",
            "git push --receive-pack=evil origin feat/x",
            // The default branch, named or as the remote's HEAD.
            "git push origin main",
            "git push origin HEAD:main",
            "git push origin feat/x:refs/heads/master",
            "git push origin trunk",
            "git push origin develop",
            "git push origin 'refs/heads/*'",
            // Global options before `push` aren't a plain push.
            "git -C ../other push origin feat/x",
            // Secrets and other irreversible actions keep asking whatever the rule.
            "git push origin feat/x && cat .env",
            "git push origin feat/x && npm publish",
        ] {
            assert!(allowed(c).is_some(), "{c} must ask");
        }
        // Without a rule, every push asks; a rule that doesn't match the command doesn't count.
        assert!(command_must_ask("git push origin feat/x", dir.path(), dir.path()).is_some());
        let other = vec!["git push upstream*".to_string()];
        assert!(command_must_ask_allowing("git push origin feat/x", dir.path(), dir.path(), &other).is_some());
    }

    #[test]
    fn a_push_of_the_default_or_an_unknown_branch_asks() {
        let rules = vec!["git push*".to_string()];
        for (branch, default) in [("main", "main"), ("release", "release"), ("master", "develop")] {
            let dir = repo(branch, default);
            for c in ["git push", "git push origin", "git push origin HEAD"] {
                assert!(command_must_ask_allowing(c, dir.path(), dir.path(), &rules).is_some(), "{c} on {branch}");
            }
        }
        // Detached HEAD, or no Git folder: the current branch is unknown.
        let dir = repo("x", "main");
        std::fs::write(dir.path().join(".git/HEAD"), "0123456789abcdef0123456789abcdef01234567\n").unwrap();
        assert!(command_must_ask_allowing("git push", dir.path(), dir.path(), &rules).is_some());
        let bare = tempfile::tempdir().unwrap();
        assert!(command_must_ask_allowing("git push origin", bare.path(), bare.path(), &rules).is_some());
        assert_eq!(command_must_ask_allowing("git push origin feat/y", bare.path(), bare.path(), &rules), None);
    }

    #[test]
    fn a_worktree_reads_its_own_branch_and_the_shared_default() {
        let main = repo("main", "main");
        let wt_git = main.path().join(".git/worktrees/wt");
        std::fs::create_dir_all(&wt_git).unwrap();
        std::fs::write(wt_git.join("HEAD"), "ref: refs/heads/feat/wt\n").unwrap();
        std::fs::write(wt_git.join("commondir"), "../..\n").unwrap();
        let wt = tempfile::tempdir().unwrap();
        std::fs::write(wt.path().join(".git"), format!("gitdir: {}\n", wt_git.display())).unwrap();
        let facts = GitFacts::read(wt.path());
        assert_eq!(facts.current_branch.as_deref(), Some("feat/wt"));
        assert_eq!(facts.default_branch.as_deref(), Some("main"));
    }

    #[test]
    fn production_and_irreversible_actions_ask() {
        for c in [
            "git push origin HEAD:main --force",
            "git push",
            "git -C ../other push origin x",
            "git -c core.hooksPath=/dev/null push",
            "npm publish",
            "cargo publish",
            "npm run deploy",
            "pnpm run deploy:prod",
            "docker push registry/app:1",
            "kubectl apply -f k8s/",
            "helm upgrade app ./chart",
            "terraform apply -auto-approve",
            "fly deploy",
            "vercel --prod",
            "wrangler deploy",
            "./deploy.sh",
            "python scripts/release.py",
            "make deploy",
            "python tools/migrate.py migrations/002_prod.sql",
            "RAILS_ENV=production rails db:migrate",
            "npx prisma migrate deploy --schema prod.prisma",
            "aws route53 change-resource-record-sets --hosted-zone-id Z1",
            "stripe refunds create --charge ch_1",
            "gh pr merge 12 --squash",
        ] {
            assert!(ask(c).is_some(), "{c} should ask");
        }
        assert!(ask("git push").unwrap().contains("pushes to a remote"));
        assert!(ask("python tools/migrate.py migrations/002_prod.sql").unwrap().contains("production"));
        for c in ["git status", "git commit -m x", "npm run build", "make test", "stripe listen", "kubectl get pods"] {
            assert_eq!(ask(c), None, "{c} should run");
        }
    }

    #[test]
    fn words_keep_quotes_and_redirections() {
        let w = words("echo 'a b' 2>&1 >>\"out file.txt\"");
        assert_eq!(w.iter().map(|w| w.text.as_str()).collect::<Vec<_>>(), ["echo", "a b", "out file.txt"]);
        assert!(w[2].redirect && !w[1].redirect);
    }

    #[test]
    fn approval_and_secret_files() {
        assert!(approval_file("approvals/G1.json") && approval_file("ops/release-approval.yaml"));
        assert!(!approval_file("src/approvals.rs"), "code about approvals is code");
        assert!(secret_file(".env") && secret_file("a/.env.local") && secret_file("keys\\id_rsa"));
        assert!(!secret_file(".env.example") && !secret_file("src/env.rs"));
        assert!(path_must_ask("approvals/G1.json", false).is_some());
        assert!(path_must_ask(".nasaq/policy.toml", true).unwrap().contains("permission"));
        assert_eq!(path_must_ask("src/main.rs", false), None);
    }
}
