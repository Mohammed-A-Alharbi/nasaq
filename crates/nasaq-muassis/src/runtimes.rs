//! Managed runtimes (pipeline.md §8.2 step 5): runtimes NASAQ installs for this user, never for
//! the whole computer, without admin rights and without touching the system `PATH`.
//!
//! - **Node**: the official build from `nodejs.org/dist`, its SHA-256 checked against the
//!   release's `SHASUMS256.txt`, unpacked into `<data>/runtimes/node/<version>/`.
//! - **Python**: `uv python install` (uv keeps its Pythons per user); see [`crate::steps`].
//!
//! Commands NASAQ runs find managed runtimes first ([`managed_bin_dirs`]); `env.local.toml`
//! lists the folders so later stages put them first on the `PATH` of the processes they start.

use std::path::{Path, PathBuf};

use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::Installed;
use crate::version::{any, compare, satisfies};

/// `<data>/runtimes`.
pub fn root() -> Option<PathBuf> {
    nasaq_platform::paths::runtimes_dir().ok()
}

/// The `bin` folder inside an unpacked Node build here.
fn node_bin(dir: &Path) -> PathBuf {
    match nasaq_platform::system::node_build("0.0.0") {
        Some((_, _, sub)) if !sub.is_empty() => dir.join(sub),
        _ => dir.to_path_buf(),
    }
}

/// The folders with managed programs, newest version first.
pub fn managed_bin_dirs() -> Option<Vec<PathBuf>> {
    let node = root()?.join("node");
    let mut versions: Vec<(String, PathBuf)> = std::fs::read_dir(&node)
        .ok()?
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_dir())
        .map(|e| (e.file_name().to_string_lossy().to_string(), e.path()))
        .filter(|(n, _)| !n.starts_with('.'))
        .collect();
    versions.sort_by(|a, b| compare(&b.0, &a.0));
    Some(versions.into_iter().map(|(_, p)| node_bin(&p)).collect())
}

#[derive(Deserialize)]
struct Release {
    version: String,
    #[serde(default)]
    lts: serde_json::Value,
}

/// The newest release in `index` (newest first, as nodejs.org lists them) that meets `want`;
/// `lts`, `stable` or nothing mean the newest LTS release.
fn pick(index: &[Release], want: &str) -> Option<String> {
    let is_lts = |r: &&Release| !matches!(r.lts, serde_json::Value::Bool(false) | serde_json::Value::Null);
    let found = if any(want) {
        index.iter().find(is_lts)
    } else {
        index.iter().find(|r| satisfies(r.version.trim_start_matches('v'), want))
    };
    found.map(|r| r.version.trim_start_matches('v').to_string())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Installs the newest official Node build that meets `want` into `<data>/runtimes/node/`.
/// Returns the version and its programs' folder; an installed version is reused.
pub async fn install_node(http: &reqwest::Client, want: &str) -> Result<Installed, String> {
    let base = "https://nodejs.org/dist";
    let index: Vec<Release> = http
        .get(format!("{base}/index.json"))
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| format!("can't read the Node release list: {e}"))?
        .json()
        .await
        .map_err(|e| format!("the Node release list didn't parse: {e}"))?;
    let version = pick(&index, want).ok_or_else(|| format!("no Node release meets `{want}`"))?;
    let (file, archive, _) = nasaq_platform::system::node_build(&version)
        .ok_or_else(|| "nodejs.org has no Node build for this computer".to_string())?;
    let runtimes = root().ok_or("no data folder for runtimes")?.join("node");
    let dest = runtimes.join(&version);
    if node_bin(&dest).join(nasaq_platform::system::exe_name("node")).is_file() {
        return Ok(Installed { version, bin_dir: node_bin(&dest) });
    }
    let sums = http
        .get(format!("{base}/v{version}/SHASUMS256.txt"))
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| format!("can't read the checksums of Node {version}: {e}"))?
        .text()
        .await
        .map_err(|e| e.to_string())?;
    let want_hash = sums
        .lines()
        .find_map(|l| l.split_once("  ").filter(|(_, f)| f.trim() == file).map(|(h, _)| h.trim().to_string()))
        .ok_or_else(|| format!("{file} isn't in the checksums of Node {version}"))?;
    let bytes = http
        .get(format!("{base}/v{version}/{file}"))
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| format!("downloading {file}: {e}"))?
        .bytes()
        .await
        .map_err(|e| format!("downloading {file}: {e}"))?;
    let got = hex(&Sha256::digest(&bytes));
    if got != want_hash {
        return Err(format!("{file} doesn't match its published SHA-256 (got {got}); nothing was installed"));
    }
    let work = runtimes.join(format!(".unpack-{version}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).map_err(|e| format!("{}: {e}", work.display()))?;
    let result = unpack(&work, &file, &bytes, archive).and_then(|top| {
        if dest.exists() {
            std::fs::remove_dir_all(&dest).map_err(|e| format!("{}: {e}", dest.display()))?;
        }
        std::fs::rename(&top, &dest).map_err(|e| format!("{}: {e}", dest.display()))
    });
    let _ = std::fs::remove_dir_all(&work);
    result?;
    Ok(Installed { version, bin_dir: node_bin(&dest) })
}

/// Unpacks the archive into `work`; returns its single top folder.
fn unpack(work: &Path, file: &str, bytes: &[u8], archive: nasaq_platform::system::Archive) -> Result<PathBuf, String> {
    use nasaq_platform::system::Archive;
    let path = work.join(file);
    std::fs::write(&path, bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    let out = work.join("out");
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    match archive {
        Archive::Zip => nasaq_warsha::install::extract_zip(&path, &out).map_err(|e| e.to_string())?,
        Archive::TarXz | Archive::TarGz => {
            let mut cmd = std::process::Command::new("tar");
            cmd.arg("-xf").arg(&path).arg("-C").arg(&out);
            nasaq_platform::system::output_text(&mut cmd, std::time::Duration::from_secs(300))
                .ok_or_else(|| format!("`tar` couldn't unpack {file}"))?;
        }
    }
    let mut tops = std::fs::read_dir(&out).map_err(|e| e.to_string())?.filter_map(|e| e.ok()).map(|e| e.path());
    match (tops.next(), tops.next()) {
        (Some(top), None) if top.is_dir() => Ok(top),
        _ => Err(format!("{file} doesn't hold a single folder")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newest_release_that_meets_the_requirement_is_picked() {
        let index: Vec<Release> = serde_json::from_str(
            r#"[{"version":"v23.4.0","lts":false},{"version":"v22.12.0","lts":"Jod"},
                {"version":"v22.11.0","lts":"Jod"},{"version":"v20.18.1","lts":"Iron"}]"#,
        )
        .unwrap();
        assert_eq!(pick(&index, "22").as_deref(), Some("22.12.0"));
        assert_eq!(pick(&index, "lts").as_deref(), Some("22.12.0"));
        assert_eq!(pick(&index, "").as_deref(), Some("22.12.0"));
        assert_eq!(pick(&index, ">=23").as_deref(), Some("23.4.0"));
        assert_eq!(pick(&index, "20").as_deref(), Some("20.18.1"));
        assert_eq!(pick(&index, "18"), None);
    }
}
