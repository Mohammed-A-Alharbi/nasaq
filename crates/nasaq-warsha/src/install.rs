//! Installing, enabling, pinning and removing Hiraf (pipeline.md §10.6–10.8).
//!
//! - The library keeps versions side by side: `<library>/<id>/<version>/hirfa.toml`. A flat
//!   `<library>/<id>/hirfa.toml` (what `scripts/install` writes) also counts, as the version its
//!   manifest names.
//! - A project's own Hiraf live in `<project>/.nasaq/hiraf/<id>/`, one version each.
//! - `<project>/.nasaq/hiraf.lock` pins a version and hash per Hirfa and can turn one off for the
//!   project; `<data>/warsha/warsha.toml` turns Hiraf off everywhere.
//! - A folder with a `SKILL.md`, or with skill folders, is wrapped in a generated `hirfa.toml`
//!   (§10.7).

use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{Manifest, Requires, frontmatter, valid_name};

/// Most files and bytes one Hirfa may hold.
const MAX_FILES: usize = 5_000;
const MAX_BYTES: u64 = 200 * 1024 * 1024;

/// Why an install, removal or state change failed.
#[derive(Debug, thiserror::Error)]
pub enum InstallError {
    #[error("{0}")]
    Invalid(String),
    #[error("{path}: {source}")]
    Io { path: PathBuf, source: std::io::Error },
    #[error("`{0}` is already installed; use --replace to overwrite it")]
    Exists(String),
    #[error("no Hirfa `{0}` is installed there")]
    Missing(String),
}

fn io(path: &Path) -> impl FnOnce(std::io::Error) -> InstallError + '_ {
    move |source| InstallError::Io { path: path.to_path_buf(), source }
}

/// Where a Hirfa is installed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Scope {
    /// The user's library, for every project.
    Library,
    /// One project's `.nasaq/hiraf/`.
    Project(PathBuf),
}

/// What a source folder would install, shown to the user before they approve it.
#[derive(Debug, Clone, Serialize)]
pub struct Inspected {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub skills: Vec<String>,
    /// Capability ids with how each method runs (`local`, `self`, `cloud`).
    pub capabilities: Vec<(String, Vec<String>)>,
    pub connections: Vec<String>,
    #[serde(skip)]
    pub requires: Requires,
    /// Runtimes, packages and tools it needs, for display.
    pub needs: Vec<String>,
    /// Set when the manifest was generated from SKILL.md folders.
    pub imported: bool,
    /// The folder to copy.
    #[serde(skip)]
    pub root: PathBuf,
    /// The manifest to write instead of the folder's own (imports).
    #[serde(skip)]
    pub manifest: Option<String>,
    /// For an import: the skill folders, copied to `skills/<name>/`.
    #[serde(skip)]
    pub skill_dirs: Vec<(String, PathBuf)>,
}

/// Read what `src` would install: a folder with `hirfa.toml` (or one level down, as a zip or git
/// checkout often has), a skill folder with `SKILL.md`, or a folder of skill folders.
pub fn inspect(src: &Path) -> Result<Inspected, InstallError> {
    let root = find_root(src)?;
    if root.join("hirfa.toml").is_file() {
        let path = root.join("hirfa.toml");
        let text = std::fs::read_to_string(&path).map_err(io(&path))?;
        let m: Manifest =
            toml::from_str(&text).map_err(|e| InstallError::Invalid(format!("{}: {e}", path.display())))?;
        if !valid_name(&m.hirfa.id) {
            return Err(InstallError::Invalid(format!(
                "id `{}` must be lowercase letters, digits and '-'",
                m.hirfa.id
            )));
        }
        // The loader's own checks: a Hirfa that installs must also load.
        let cat = crate::Catalog::from_hirfa_dirs(&[(root.clone(), crate::Source::Library)]);
        if let Some(p) = cat.problems.first() {
            return Err(InstallError::Invalid(p.to_string()));
        }
        let version = if m.hirfa.version.is_empty() { "0.0.0".into() } else { m.hirfa.version.clone() };
        if !valid_version(&version) {
            return Err(InstallError::Invalid(format!("version `{version}` must be like 1.2.0")));
        }
        return Ok(Inspected {
            name: if m.hirfa.name.is_empty() { m.hirfa.id.clone() } else { m.hirfa.name.clone() },
            id: m.hirfa.id,
            version,
            description: m.hirfa.description,
            skills: cat.skills.iter().map(|s| s.name.clone()).collect(),
            capabilities: cat
                .capabilities
                .iter()
                .map(|c| (c.id.clone(), c.methods.iter().map(|m| m.run.name().to_string()).collect()))
                .collect(),
            connections: cat.connections.iter().map(|c| c.id.clone()).collect(),
            needs: needs(&m.requires),
            requires: m.requires,
            imported: false,
            root,
            manifest: None,
            skill_dirs: Vec::new(),
        });
    }
    import_skills(&root)
}

/// The folder holding the Hirfa: `src` itself, or its only subfolder when `src` holds nothing else.
fn find_root(src: &Path) -> Result<PathBuf, InstallError> {
    if !src.is_dir() {
        return Err(InstallError::Invalid(format!("{} isn't a folder", src.display())));
    }
    if src.join("hirfa.toml").is_file() || src.join("SKILL.md").is_file() {
        return Ok(src.to_path_buf());
    }
    let entries: Vec<PathBuf> = std::fs::read_dir(src)
        .map_err(io(src))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| !hidden(p))
        .collect();
    if let [only] = entries.as_slice()
        && only.is_dir()
        && (only.join("hirfa.toml").is_file() || only.join("SKILL.md").is_file())
    {
        return Ok(only.clone());
    }
    Ok(src.to_path_buf())
}

fn hidden(p: &Path) -> bool {
    p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with('.') || n == "__MACOSX")
}

/// Wrap `SKILL.md` folders in a generated manifest (§10.7).
fn import_skills(root: &Path) -> Result<Inspected, InstallError> {
    let mut found: Vec<(String, String, String, PathBuf)> = Vec::new(); // name, description, version, dir
    let mut read = |dir: &Path| -> Result<(), InstallError> {
        let md = dir.join("SKILL.md");
        let text = std::fs::read_to_string(&md).map_err(io(&md))?;
        let (name, description, _) = frontmatter(&text).ok_or_else(|| {
            InstallError::Invalid(format!("{}: needs frontmatter with `name` and `description`", md.display()))
        })?;
        if !valid_name(&name) {
            return Err(InstallError::Invalid(format!(
                "{}: skill name `{name}` must be lowercase letters, digits and '-'",
                md.display()
            )));
        }
        let version = frontmatter_field(&text, "version").filter(|v| valid_version(v)).unwrap_or("0.1.0".into());
        found.push((name, description, version, dir.to_path_buf()));
        Ok(())
    };
    let single = root.join("SKILL.md").is_file();
    if single {
        read(root)?;
    } else {
        let mut dirs: Vec<PathBuf> = std::fs::read_dir(root)
            .map_err(io(root))?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.is_dir() && !hidden(p))
            .collect();
        // A `skills/` folder of skill folders counts as the folder itself.
        if dirs.iter().all(|d| !d.join("SKILL.md").is_file()) && root.join("skills").is_dir() {
            dirs = std::fs::read_dir(root.join("skills"))
                .map_err(io(root))?
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.is_dir() && !hidden(p))
                .collect();
        }
        dirs.sort();
        for d in dirs.iter().filter(|d| d.join("SKILL.md").is_file()) {
            read(d)?;
        }
    }
    if found.is_empty() {
        return Err(InstallError::Invalid(format!(
            "{} has no hirfa.toml and no SKILL.md (a skill folder, or a folder of them)",
            root.display()
        )));
    }
    let (id, description, version) = if single {
        (found[0].0.clone(), found[0].1.clone(), found[0].2.clone())
    } else {
        let raw = root.file_name().and_then(|n| n.to_str()).unwrap_or("skills");
        // The skills' own version when they all give the same one (they usually ship together).
        let first = &found[0].2;
        let version = if found.iter().all(|f| &f.2 == first) { first.clone() } else { "0.1.0".to_string() };
        (slug(raw), format!("Skills imported from {raw}: {}", names(&found)), version)
    };
    if !valid_name(&id) {
        return Err(InstallError::Invalid(format!("can't make a Hirfa id from `{id}`")));
    }
    let skills: Vec<String> = found.iter().map(|f| format!("skills/{}", f.0)).collect();
    let manifest = format!(
        "# Generated by NASAQ from SKILL.md folders (pipeline.md §10.7).\n[hirfa]\nid = {}\nname = {}\nversion = {}\ndescription = {}\n\n[provides]\nskills = {}\n",
        toml_str(&id),
        toml_str(&id),
        toml_str(&version),
        toml_str(&description),
        toml::Value::Array(skills.iter().map(|s| toml::Value::String(s.clone())).collect()),
    );
    Ok(Inspected {
        name: id.clone(),
        id,
        version,
        description,
        skills: found.iter().map(|f| f.0.clone()).collect(),
        capabilities: Vec::new(),
        connections: Vec::new(),
        requires: Requires::default(),
        needs: Vec::new(),
        imported: true,
        root: root.to_path_buf(),
        manifest: Some(manifest),
        skill_dirs: found.into_iter().map(|f| (f.0, f.3)).collect(),
    })
}

fn names(found: &[(String, String, String, PathBuf)]) -> String {
    found.iter().map(|f| f.0.as_str()).collect::<Vec<_>>().join(", ")
}

fn toml_str(s: &str) -> String {
    toml::Value::String(s.to_string()).to_string()
}

fn frontmatter_field(text: &str, key: &str) -> Option<String> {
    let rest = text.strip_prefix('\u{feff}').unwrap_or(text).strip_prefix("---")?;
    let head = &rest[..rest.find("\n---")?];
    head.lines().find_map(|l| {
        let (k, v) = l.split_once(':')?;
        (k.trim() == key).then(|| v.trim().trim_matches('"').trim_matches('\'').to_string())
    })
}

/// A Hirfa id from a folder name: lowercase, other characters become '-'.
pub fn slug(raw: &str) -> String {
    let mut out = String::new();
    for c in raw.chars() {
        let c = c.to_ascii_lowercase();
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            out.push(c);
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    out.trim_end_matches('-').chars().take(64).collect()
}

fn needs(r: &Requires) -> Vec<String> {
    let mut out: Vec<String> = r.runtimes.iter().map(|(k, v)| format!("{k} {v}")).collect();
    if !r.python_packages.is_empty() {
        out.push(format!("Python packages: {}", r.python_packages.join(", ")));
    }
    if !r.node_packages.is_empty() {
        out.push(format!("Node packages: {}", r.node_packages.join(", ")));
    }
    if !r.tools.is_empty() {
        out.push(format!("tools: {}", r.tools.join(", ")));
    }
    out
}

/// Where `ins` goes in `scope`.
pub fn destination(ins: &Inspected, scope: &Scope) -> Result<PathBuf, InstallError> {
    Ok(match scope {
        Scope::Library => library()?.join(&ins.id).join(&ins.version),
        Scope::Project(root) => root.join(".nasaq").join("hiraf").join(&ins.id),
    })
}

fn library() -> Result<PathBuf, InstallError> {
    crate::library_dir().ok_or_else(|| InstallError::Invalid("no data folder for the library".into()))
}

/// Copy what `inspect` found into `scope`. The copy lands in a temporary folder beside the target
/// and is renamed into place, so a failed install leaves nothing half-written.
pub fn install(ins: &Inspected, scope: &Scope, replace: bool) -> Result<PathBuf, InstallError> {
    let dest = destination(ins, scope)?;
    if dest.exists() && !replace {
        return Err(InstallError::Exists(format!("{} {}", ins.id, ins.version)));
    }
    let parent = dest.parent().ok_or_else(|| InstallError::Invalid("bad destination".into()))?;
    std::fs::create_dir_all(parent).map_err(io(parent))?;
    let tmp = parent.join(format!(".installing-{}-{}", ins.id, std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let mut budget = (0usize, 0u64);
    let copied = (|| {
        match &ins.manifest {
            None => copy_tree(&ins.root, &tmp, &mut budget)?,
            Some(text) => {
                for (name, dir) in &ins.skill_dirs {
                    copy_tree(dir, &tmp.join("skills").join(name), &mut budget)?;
                }
                let path = tmp.join("hirfa.toml");
                nasaq_storage::write_atomic(&path, text.as_bytes())
                    .map_err(|e| InstallError::Invalid(format!("{}: {e}", path.display())))?;
            }
        }
        Ok::<_, InstallError>(())
    })();
    if let Err(e) = copied {
        let _ = std::fs::remove_dir_all(&tmp);
        return Err(e);
    }
    if dest.exists() {
        let old = parent.join(format!(".replaced-{}-{}", ins.id, std::process::id()));
        std::fs::rename(&dest, &old).map_err(io(&dest))?;
        if let Err(e) = std::fs::rename(&tmp, &dest) {
            let _ = std::fs::rename(&old, &dest);
            let _ = std::fs::remove_dir_all(&tmp);
            return Err(InstallError::Io { path: dest, source: e });
        }
        let _ = std::fs::remove_dir_all(&old);
    } else {
        std::fs::rename(&tmp, &dest).map_err(io(&dest))?;
    }
    Ok(dest)
}

/// Copy a folder, skipping `.git`, links and hidden build leftovers, within the size limits.
fn copy_tree(src: &Path, dest: &Path, budget: &mut (usize, u64)) -> Result<(), InstallError> {
    std::fs::create_dir_all(dest).map_err(io(dest))?;
    let mut entries: Vec<std::fs::DirEntry> = std::fs::read_dir(src).map_err(io(src))?.filter_map(Result::ok).collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let name = e.file_name();
        let n = name.to_string_lossy();
        if n == ".git" || n == "__pycache__" || n == "node_modules" || n == ".DS_Store" {
            continue;
        }
        let ty = e.file_type().map_err(io(&e.path()))?;
        if ty.is_symlink() {
            continue; // A link could point outside the Hirfa.
        }
        let (from, to) = (e.path(), dest.join(&name));
        if ty.is_dir() {
            copy_tree(&from, &to, budget)?;
        } else if ty.is_file() {
            let len = e.metadata().map_err(io(&from))?.len();
            budget.0 += 1;
            budget.1 += len;
            if budget.0 > MAX_FILES || budget.1 > MAX_BYTES {
                return Err(InstallError::Invalid(format!(
                    "too big: a Hirfa may hold at most {MAX_FILES} files and {} MB",
                    MAX_BYTES / 1024 / 1024
                )));
            }
            std::fs::copy(&from, &to).map_err(io(&from))?;
        }
    }
    Ok(())
}

/// Unpack a `.zip` into `dest`, refusing entries that would land outside it and links.
pub fn extract_zip(zip_path: &Path, dest: &Path) -> Result<(), InstallError> {
    let file = std::fs::File::open(zip_path).map_err(io(zip_path))?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|e| InstallError::Invalid(format!("{}: {e}", zip_path.display())))?;
    if archive.len() > MAX_FILES {
        return Err(InstallError::Invalid(format!("the zip holds more than {MAX_FILES} entries")));
    }
    let mut total = 0u64;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| InstallError::Invalid(format!("zip entry {i}: {e}")))?;
        let Some(rel) = entry.enclosed_name() else {
            return Err(InstallError::Invalid(format!(
                "zip entry `{}` points outside the folder",
                entry.name().unwrap_or_default()
            )));
        };
        if entry.is_symlink() {
            continue;
        }
        let out = dest.join(rel);
        if entry.is_dir() {
            std::fs::create_dir_all(&out).map_err(io(&out))?;
            continue;
        }
        total += entry.size();
        if total > MAX_BYTES {
            return Err(InstallError::Invalid("the zip unpacks to more than the size limit".into()));
        }
        if let Some(p) = out.parent() {
            std::fs::create_dir_all(p).map_err(io(p))?;
        }
        let mut f = std::fs::File::create(&out).map_err(io(&out))?;
        std::io::copy(&mut entry, &mut f).map_err(io(&out))?;
    }
    Ok(())
}

/// Delete a Hirfa: one version, or every version when `version` is `None`.
pub fn remove(id: &str, version: Option<&str>, scope: &Scope) -> Result<Vec<PathBuf>, InstallError> {
    if !valid_name(id) {
        return Err(InstallError::Invalid(format!("`{id}` isn't a Hirfa id")));
    }
    let mut gone = Vec::new();
    match scope {
        Scope::Project(root) => {
            let dir = root.join(".nasaq").join("hiraf").join(id);
            if !dir.join("hirfa.toml").is_file() {
                return Err(InstallError::Missing(id.into()));
            }
            std::fs::remove_dir_all(&dir).map_err(io(&dir))?;
            gone.push(dir);
        }
        Scope::Library => {
            let lib = library()?;
            for (v, dir) in versions(&lib, id) {
                if version.is_none_or(|want| want == v) {
                    if dir == lib.join(id) {
                        // A flat install holds the Hirfa's own files: keep versioned subfolders.
                        remove_flat(&dir)?;
                    } else {
                        std::fs::remove_dir_all(&dir).map_err(io(&dir))?;
                    }
                    gone.push(dir);
                }
            }
            if gone.is_empty() {
                return Err(InstallError::Missing(match version {
                    Some(v) => format!("{id} {v}"),
                    None => id.into(),
                }));
            }
            let top = lib.join(id);
            if top.is_dir() && std::fs::read_dir(&top).map(|mut d| d.next().is_none()).unwrap_or(false) {
                let _ = std::fs::remove_dir(&top);
            }
        }
    }
    Ok(gone)
}

/// Delete a flat install's own files, keeping version subfolders (those with a `hirfa.toml`).
fn remove_flat(dir: &Path) -> Result<(), InstallError> {
    for e in std::fs::read_dir(dir).map_err(io(dir))?.filter_map(Result::ok) {
        let p = e.path();
        if p.is_dir() && p.join("hirfa.toml").is_file() {
            continue;
        }
        if p.is_dir() { std::fs::remove_dir_all(&p) } else { std::fs::remove_file(&p) }.map_err(io(&p))?;
    }
    Ok(())
}

/// What [`sync_bundled`] did with one bundled Hirfa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Synced {
    Added,
    Updated {
        from: String,
    },
    Current,
    /// The library holds a newer version (installed by hand): left alone.
    Newer {
        installed: String,
    },
}

/// Bring the library's built-in Hiraf up to date from a bundled `hiraf/` folder (next to the
/// `nasaq` executable in a release, or the repository's for `scripts/install`).
///
/// Each bundled Hirfa lives flat at `<library>/<id>/` (other versions the user installed sit in
/// subfolders and are never touched). It is copied when missing, replaced when the bundle is newer
/// or the same version with different files, and left alone when the library's is newer.
pub fn sync_bundled(bundled: &Path, library: &Path) -> Result<Vec<(String, String, Synced)>, InstallError> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(bundled) else { return Ok(out) };
    let mut dirs: Vec<PathBuf> =
        rd.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.is_dir() && !hidden(p)).collect();
    dirs.sort();
    for dir in dirs {
        let Some(id) = dir.file_name().map(|n| n.to_string_lossy().to_string()) else { continue };
        let Some(version) = manifest_version(&dir, &id) else { continue };
        let target = library.join(&id);
        let action = match manifest_version(&target, &id) {
            None => Synced::Added,
            Some(have) => match compare_versions(&version, &have) {
                Ordering::Greater => Synced::Updated { from: have },
                Ordering::Less => Synced::Newer { installed: have },
                Ordering::Equal => {
                    if hash_dir(&dir).ok() == flat_hash(&target) {
                        Synced::Current
                    } else {
                        Synced::Updated { from: have }
                    }
                }
            },
        };
        if matches!(action, Synced::Added | Synced::Updated { .. }) {
            if target.is_dir() {
                remove_flat(&target)?;
            }
            copy_tree(&dir, &target, &mut (0, 0))?;
        }
        out.push((id, version, action));
    }
    Ok(out)
}

/// The hash of a flat install's own files, leaving out versioned subfolders.
fn flat_hash(dir: &Path) -> Option<String> {
    hash_files(dir, true).ok()
}

/// The installed versions of `id` under a library-style root, newest first.
pub fn versions(root: &Path, id: &str) -> Vec<(String, PathBuf)> {
    let top = root.join(id);
    let mut out = Vec::new();
    if let Some(v) = manifest_version(&top, id) {
        out.push((v, top.clone()));
    }
    if let Ok(rd) = std::fs::read_dir(&top) {
        for e in rd.filter_map(Result::ok) {
            let p = e.path();
            if p.is_dir()
                && !hidden(&p)
                && let Some(v) = manifest_version(&p, id)
            {
                out.push((v, p));
            }
        }
    }
    out.sort_by(|a, b| compare_versions(&b.0, &a.0));
    out
}

/// The version named by `dir/hirfa.toml` when its id is `id`.
pub(crate) fn manifest_version(dir: &Path, id: &str) -> Option<String> {
    let text = std::fs::read_to_string(dir.join("hirfa.toml")).ok()?;
    let m: Manifest = toml::from_str(&text).ok()?;
    (m.hirfa.id == id).then(|| if m.hirfa.version.is_empty() { "0.0.0".into() } else { m.hirfa.version })
}

fn valid_version(v: &str) -> bool {
    let core = v.split(['-', '+']).next().unwrap_or("");
    !core.is_empty() && core.split('.').all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
}

/// Compare dotted versions numerically (`1.10.0` > `1.9.2`); a pre-release sorts before its release.
pub fn compare_versions(a: &str, b: &str) -> Ordering {
    let split = |v: &str| -> (Vec<u64>, bool) {
        let (core, pre) = match v.split_once('-') {
            Some((c, _)) => (c, true),
            None => (v.split('+').next().unwrap_or(v), false),
        };
        (core.split('.').map(|p| p.parse().unwrap_or(0)).collect(), pre)
    };
    let ((mut x, xp), (mut y, yp)) = (split(a), split(b));
    let n = x.len().max(y.len());
    x.resize(n, 0);
    y.resize(n, 0);
    x.cmp(&y).then(yp.cmp(&xp)).then_with(|| a.cmp(b))
}

/// SHA-256 over a Hirfa folder: every file's relative path and bytes, in sorted order, skipping
/// what an install skips. The same folder on Windows and Linux gives the same hash.
pub fn hash_dir(dir: &Path) -> Result<String, InstallError> {
    hash_files(dir, false)
}

/// [`hash_dir`], optionally skipping top-level subfolders that are Hiraf of their own (versions).
fn hash_files(dir: &Path, skip_versions: bool) -> Result<String, InstallError> {
    let mut files = Vec::new();
    walk(dir, dir, &mut files)?;
    if skip_versions {
        files.retain(|rel| match rel.split_once('/') {
            Some((top, _)) => !dir.join(top).join("hirfa.toml").is_file(),
            None => true,
        });
    }
    files.sort();
    let mut h = Sha256::new();
    for rel in files {
        let bytes = std::fs::read(dir.join(&rel)).map_err(io(&dir.join(&rel)))?;
        h.update(rel.as_bytes());
        h.update([0]);
        h.update((bytes.len() as u64).to_le_bytes());
        h.update(&bytes);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

fn walk(base: &Path, dir: &Path, out: &mut Vec<String>) -> Result<(), InstallError> {
    for e in std::fs::read_dir(dir).map_err(io(dir))?.filter_map(Result::ok) {
        let n = e.file_name().to_string_lossy().to_string();
        if n == ".git" || n == "__pycache__" || n == "node_modules" || n == ".DS_Store" {
            continue;
        }
        let ty = e.file_type().map_err(io(&e.path()))?;
        if ty.is_dir() {
            walk(base, &e.path(), out)?;
        } else if ty.is_file() {
            let rel = e.path().strip_prefix(base).unwrap_or(&e.path()).to_string_lossy().replace('\\', "/");
            out.push(rel);
        }
    }
    Ok(())
}

/// A project's `.nasaq/hiraf.lock`: pinned versions and per-project on/off (schema 1).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Lock {
    pub schema: u32,
    #[serde(default, rename = "hirfa")]
    pub pins: Vec<Pin>,
}

/// One Hirfa in a project's lock.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Pin {
    pub id: String,
    /// The library version the project uses; newest installed when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// The hash of that version's folder when it was pinned.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    /// `false` turns the Hirfa off for this project; absent follows the library setting.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
}

impl Lock {
    /// The lock file of the project at `root`.
    pub fn path(root: &Path) -> PathBuf {
        root.join(".nasaq").join("hiraf.lock")
    }

    /// Read a project's lock; a missing file is an empty lock.
    pub fn read(root: &Path) -> Result<Self, InstallError> {
        let path = Self::path(root);
        match std::fs::read_to_string(&path) {
            Ok(t) => {
                let l: Lock =
                    toml::from_str(&t).map_err(|e| InstallError::Invalid(format!("{}: {e}", path.display())))?;
                if l.schema > 1 {
                    return Err(InstallError::Invalid(format!(
                        "{}: schema {} is newer than this NASAQ",
                        path.display(),
                        l.schema
                    )));
                }
                Ok(l)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Lock { schema: 1, pins: Vec::new() }),
            Err(e) => Err(InstallError::Io { path, source: e }),
        }
    }

    /// Write it atomically; an empty lock deletes the file.
    pub fn write(&self, root: &Path) -> Result<(), InstallError> {
        let path = Self::path(root);
        let pins: Vec<Pin> = self.pins.iter().filter(|p| p.version.is_some() || p.enabled.is_some()).cloned().collect();
        if pins.is_empty() {
            let _ = std::fs::remove_file(&path);
            return Ok(());
        }
        let out = Lock { schema: 1, pins };
        let text = format!(
            "# Hiraf this project uses (pipeline.md §10.6). Written by `nasaq hirfa`; commit it.\n{}",
            toml::to_string(&out).map_err(|e| InstallError::Invalid(e.to_string()))?
        );
        nasaq_storage::write_atomic(&path, text.as_bytes()).map_err(|e| InstallError::Invalid(e.to_string()))
    }

    /// The entry for `id`, added when missing.
    pub fn entry(&mut self, id: &str) -> &mut Pin {
        if let Some(i) = self.pins.iter().position(|p| p.id == id) {
            return &mut self.pins[i];
        }
        self.pins.push(Pin { id: id.into(), ..Default::default() });
        self.pins.sort_by(|a, b| a.id.cmp(&b.id));
        let i = self.pins.iter().position(|p| p.id == id).unwrap_or(0);
        &mut self.pins[i]
    }

    /// The entry for `id`, if any.
    pub fn get(&self, id: &str) -> Option<&Pin> {
        self.pins.iter().find(|p| p.id == id)
    }
}

/// The library-wide state: Hiraf turned off for every project (`<data>/warsha/warsha.toml`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct State {
    #[serde(default)]
    pub schema: u32,
    #[serde(default)]
    pub disabled: BTreeSet<String>,
}

impl State {
    fn path() -> Option<PathBuf> {
        Some(crate::library_dir()?.parent()?.join("warsha.toml"))
    }

    /// Read it; missing or unreadable means nothing is turned off.
    pub fn read() -> Self {
        Self::path()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|t| toml::from_str(&t).ok())
            .unwrap_or_default()
    }

    /// Write it atomically.
    pub fn write(&self) -> Result<(), InstallError> {
        let path = Self::path().ok_or_else(|| InstallError::Invalid("no data folder for the library".into()))?;
        let out = State { schema: 1, disabled: self.disabled.clone() };
        let text = toml::to_string(&out).map_err(|e| InstallError::Invalid(e.to_string()))?;
        nasaq_storage::write_atomic(&path, text.as_bytes()).map_err(|e| InstallError::Invalid(e.to_string()))
    }
}

/// Turn a Hirfa on or off, for every project or for the project at `project` only.
pub fn set_enabled(id: &str, enabled: bool, project: Option<&Path>) -> Result<(), InstallError> {
    if !valid_name(id) {
        return Err(InstallError::Invalid(format!("`{id}` isn't a Hirfa id")));
    }
    match project {
        Some(root) => {
            let mut lock = Lock::read(root)?;
            lock.entry(id).enabled = Some(enabled);
            lock.write(root)
        }
        None => {
            let mut st = State::read();
            if enabled {
                st.disabled.remove(id);
            } else {
                st.disabled.insert(id.into());
            }
            st.write()
        }
    }
}

/// Pin the project at `root` to `version` of `id` (the newest installed when `None`), recording
/// its hash; returns the pin. `None` with `unpin` removes the pin.
pub fn pin(root: &Path, id: &str, version: Option<&str>) -> Result<Pin, InstallError> {
    let lib = library()?;
    let found = versions(&lib, id);
    let (v, dir) = match version {
        Some(want) => {
            found.into_iter().find(|(v, _)| v == want).ok_or_else(|| InstallError::Missing(format!("{id} {want}")))?
        }
        None => found.into_iter().next().ok_or_else(|| InstallError::Missing(id.into()))?,
    };
    let sha = hash_dir(&dir)?;
    let mut lock = Lock::read(root)?;
    let e = lock.entry(id);
    e.version = Some(v);
    e.sha256 = Some(sha);
    let out = e.clone();
    lock.write(root)?;
    Ok(out)
}

/// Remove a project's pin on `id` (its on/off setting stays).
pub fn unpin(root: &Path, id: &str) -> Result<(), InstallError> {
    let mut lock = Lock::read(root)?;
    let e = lock.entry(id);
    e.version = None;
    e.sha256 = None;
    lock.write(root)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(p: &Path, text: &str) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    #[test]
    fn bundled_hiraf_are_added_updated_and_never_downgraded() {
        let bundle = tempfile::tempdir().unwrap();
        let lib = tempfile::tempdir().unwrap();
        let write = |dir: &Path, v: &str, body: &str| {
            std::fs::create_dir_all(dir).unwrap();
            std::fs::write(
                dir.join("hirfa.toml"),
                format!("[hirfa]\nid = \"docs\"\nname = \"D\"\nversion = \"{v}\"\n"),
            )
            .unwrap();
            std::fs::write(dir.join("note.txt"), body).unwrap();
        };
        write(&bundle.path().join("docs"), "1.0.0", "a");
        assert_eq!(sync_bundled(bundle.path(), lib.path()).unwrap()[0].2, Synced::Added);
        assert_eq!(sync_bundled(bundle.path(), lib.path()).unwrap()[0].2, Synced::Current);
        // A version the user installed by hand sits in a subfolder and survives updates.
        write(&lib.path().join("docs").join("0.5.0"), "0.5.0", "mine");
        assert_eq!(sync_bundled(bundle.path(), lib.path()).unwrap()[0].2, Synced::Current);
        write(&bundle.path().join("docs"), "1.0.0", "changed");
        assert!(matches!(sync_bundled(bundle.path(), lib.path()).unwrap()[0].2, Synced::Updated { .. }));
        assert_eq!(std::fs::read_to_string(lib.path().join("docs/note.txt")).unwrap(), "changed");
        assert!(lib.path().join("docs/0.5.0/hirfa.toml").is_file(), "the user's version stays");
        write(&lib.path().join("docs"), "2.0.0", "newer");
        assert!(matches!(sync_bundled(bundle.path(), lib.path()).unwrap()[0].2, Synced::Newer { .. }));
        assert_eq!(std::fs::read_to_string(lib.path().join("docs/note.txt")).unwrap(), "newer");
    }

    #[test]
    fn versions_compare_by_number() {
        assert_eq!(compare_versions("1.10.0", "1.9.2"), Ordering::Greater);
        assert_eq!(compare_versions("1.0", "1.0.0"), Ordering::Equal.then("1.0".cmp("1.0.0")));
        assert_eq!(compare_versions("2.0.0-rc.1", "2.0.0"), Ordering::Less);
        assert!(valid_version("1.2.3") && valid_version("0.1.0-beta") && !valid_version("one"));
    }

    #[test]
    fn a_skill_folder_is_wrapped_and_installs_into_a_project() {
        let d = tempfile::tempdir().unwrap();
        let src = d.path().join("pdf-tools");
        write(
            &src.join("SKILL.md"),
            "---\nname: pdf-tools\ndescription: Work with PDFs\nversion: 2.1.0\n---\nUse pypdf.\n",
        );
        write(&src.join("scripts/run.py"), "print(1)\n");
        write(&src.join(".git/HEAD"), "ref\n");
        let ins = inspect(&src).unwrap();
        assert!(ins.imported);
        assert_eq!((ins.id.as_str(), ins.version.as_str()), ("pdf-tools", "2.1.0"));
        let project = d.path().join("proj");
        let dest = install(&ins, &Scope::Project(project.clone()), false).unwrap();
        assert!(dest.join("skills/pdf-tools/scripts/run.py").is_file());
        assert!(!dest.join("skills/pdf-tools/.git").exists(), ".git is never copied");
        let cat = crate::Catalog::from_roots(&[(project.join(".nasaq/hiraf"), crate::Source::Project)]);
        assert_eq!(cat.skills.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["pdf-tools"]);
        assert!(matches!(install(&ins, &Scope::Project(project.clone()), false), Err(InstallError::Exists(_))));
        install(&ins, &Scope::Project(project.clone()), true).unwrap();
        remove("pdf-tools", None, &Scope::Project(project.clone())).unwrap();
        assert!(!dest.exists());
    }

    #[test]
    fn a_folder_of_skills_becomes_one_hirfa_and_bad_ones_are_refused() {
        let d = tempfile::tempdir().unwrap();
        let src = d.path().join("My Skills");
        write(&src.join("a/SKILL.md"), "---\nname: alpha\ndescription: A\n---\nx\n");
        write(&src.join("b/SKILL.md"), "---\nname: beta\ndescription: B\n---\ny\n");
        let ins = inspect(&src).unwrap();
        assert_eq!(ins.id, "my-skills");
        assert_eq!(ins.skills, ["alpha", "beta"]);
        assert_eq!(ins.version, "0.1.0", "no version given");
        let both = d.path().join("kit/skills");
        write(&both.join("a/SKILL.md"), "---\nname: alpha\ndescription: A\nversion: 1.10.0\n---\nx\n");
        write(&both.join("b/SKILL.md"), "---\nname: beta\ndescription: B\nversion: 1.10.0\n---\ny\n");
        let kit = inspect(&d.path().join("kit")).unwrap();
        assert_eq!((kit.id.as_str(), kit.version.as_str()), ("kit", "1.10.0"), "the skills' shared version");
        write(&both.join("b/SKILL.md"), "---\nname: beta\ndescription: B\nversion: 2.0.0\n---\ny\n");
        assert_eq!(inspect(&d.path().join("kit")).unwrap().version, "0.1.0", "versions that differ");
        write(&d.path().join("bad/SKILL.md"), "---\nname: Bad Name\ndescription: B\n---\n");
        assert!(matches!(inspect(&d.path().join("bad")), Err(InstallError::Invalid(_))));
        assert!(matches!(inspect(&d.path().join("empty-nothing")), Err(InstallError::Invalid(_))));
    }

    #[test]
    fn the_hash_ignores_git_and_sees_any_edit() {
        let d = tempfile::tempdir().unwrap();
        write(&d.path().join("hirfa.toml"), "[hirfa]\nid = \"x\"\n");
        write(&d.path().join("skills/s/SKILL.md"), "one");
        let a = hash_dir(d.path()).unwrap();
        write(&d.path().join(".git/x"), "noise");
        assert_eq!(hash_dir(d.path()).unwrap(), a);
        write(&d.path().join("skills/s/SKILL.md"), "two");
        assert_ne!(hash_dir(d.path()).unwrap(), a);
    }

    #[test]
    fn zip_entries_outside_the_folder_are_refused() {
        use std::io::Write;
        let d = tempfile::tempdir().unwrap();
        let mk = |name: &str, entries: &[(&str, &str)]| {
            let p = d.path().join(name);
            let mut z = zip::ZipWriter::new(std::fs::File::create(&p).unwrap());
            for (n, body) in entries {
                z.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap();
                z.write_all(body.as_bytes()).unwrap();
            }
            z.finish().unwrap();
            p
        };
        let good = mk("good.zip", &[("pkg/hirfa.toml", "[hirfa]\nid = \"pkg\"\n"), ("pkg/README.md", "hi")]);
        let out = d.path().join("out");
        extract_zip(&good, &out).unwrap();
        assert!(out.join("pkg/README.md").is_file());
        assert_eq!(find_root(&out).unwrap(), out.join("pkg"), "one top folder is the Hirfa");
        let evil = mk("evil.zip", &[("../escape.txt", "x")]);
        assert!(matches!(extract_zip(&evil, &d.path().join("out2")), Err(InstallError::Invalid(_))));
        assert!(!d.path().join("escape.txt").exists());
    }

    #[test]
    fn the_lock_round_trips_and_an_empty_one_is_no_file() {
        let d = tempfile::tempdir().unwrap();
        let mut l = Lock::read(d.path()).unwrap();
        l.entry("github").enabled = Some(false);
        l.entry("docs").version = Some("1.0.0".into());
        l.write(d.path()).unwrap();
        let back = Lock::read(d.path()).unwrap();
        assert_eq!(back.pins.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["docs", "github"]);
        assert_eq!(back.get("github").unwrap().enabled, Some(false));
        let mut l = back;
        l.pins.clear();
        l.write(d.path()).unwrap();
        assert!(!Lock::path(d.path()).exists());
    }
}
