//! How a person installs the tools NASAQ never installs itself (pipeline.md §8.2 step 5: system
//! tools are guided). Each guide has the exact command for Windows and for Linux; per-user
//! installers are preferred, and nothing here is run by NASAQ.

use crate::model::Guide;

fn guide(summary: &str, windows: &str, linux: &str, docs: &str) -> Guide {
    Guide {
        summary: summary.into(),
        windows: windows.into(),
        linux: linux.into(),
        docs: docs.into(),
        then: "retry_env_step".into(),
    }
}

/// The guide for tool or runtime `id` (`rust`, `flutter`, `docker`…), if NASAQ knows one.
pub fn for_tool(id: &str) -> Option<Guide> {
    Some(match id {
        "git" => guide(
            "Install Git",
            "winget install --id Git.Git -e --scope user",
            "sudo apt install git    # Fedora: sudo dnf install git",
            "https://git-scm.com/downloads",
        ),
        "uv" => guide(
            "Install uv, the Python manager NASAQ uses (for this user; no admin rights)",
            "powershell -ExecutionPolicy ByPass -c \"irm https://astral.sh/uv/install.ps1 | iex\"",
            "curl -LsSf https://astral.sh/uv/install.sh | sh",
            "https://docs.astral.sh/uv/getting-started/installation/",
        ),
        "python" => guide(
            "Install Python (or install uv and plan again: NASAQ then installs Python for you)",
            "winget install -e --id Python.Python.3.12 --scope user",
            "sudo apt install python3 python3-venv",
            "https://www.python.org/downloads/",
        ),
        "node" | "npm" => guide(
            "Install Node.js",
            "winget install -e --id OpenJS.NodeJS.LTS",
            "curl -fsSL https://fnm.vercel.app/install | bash && fnm install --lts",
            "https://nodejs.org/en/download",
        ),
        "rust" | "rustc" | "cargo" => guide(
            "Install Rust with rustup (for this user; no admin rights)",
            "winget install --id Rustlang.Rustup -e",
            "curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y",
            "https://rustup.rs",
        ),
        "flutter" | "dart" => guide(
            "Install the Flutter SDK into a folder of yours and add its bin folder to your PATH",
            "git clone https://github.com/flutter/flutter.git -b stable $env:USERPROFILE\\flutter",
            "git clone https://github.com/flutter/flutter.git -b stable ~/flutter && echo 'export PATH=\"$HOME/flutter/bin:$PATH\"' >> ~/.bashrc",
            "https://docs.flutter.dev/get-started/install",
        ),
        "go" => guide(
            "Install Go",
            "winget install -e --id GoLang.Go",
            "sudo apt install golang-go",
            "https://go.dev/doc/install",
        ),
        "docker" => guide(
            "Install Docker Desktop (Windows) or Docker Engine (Linux), then start it",
            "winget install -e --id Docker.DockerDesktop",
            "curl -fsSL https://get.docker.com | sh && sudo usermod -aG docker $USER",
            "https://docs.docker.com/get-started/get-docker/",
        ),
        "podman" => guide(
            "Install Podman, then start its machine",
            "winget install -e --id RedHat.Podman && podman machine init && podman machine start",
            "sudo apt install podman",
            "https://podman.io/docs/installation",
        ),
        "wsl" => guide(
            "Turn on WSL 2 (Docker Desktop needs it on Windows); this one needs an administrator once",
            "wsl --install",
            "",
            "https://learn.microsoft.com/windows/wsl/install",
        ),
        "pnpm" => guide("Install pnpm", "npm install -g pnpm", "npm install -g pnpm", "https://pnpm.io/installation"),
        _ => return None,
    })
}

/// A guide for a tool NASAQ doesn't know: look it up.
pub fn unknown(id: &str) -> Guide {
    guide(&format!("Install `{id}` and make sure it is on your PATH"), "", "", "")
}

/// Docker or Podman for the container tier or a service.
pub fn container_engine() -> Guide {
    let mut g = for_tool("docker").unwrap_or_else(|| unknown("docker"));
    g.summary = "Install and start Docker Desktop or Podman (on Windows Docker Desktop needs WSL 2)".into();
    g.then = "env_plan".into();
    g
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_system_tool_has_commands_for_both_systems() {
        for id in ["git", "uv", "python", "node", "rust", "cargo", "flutter", "go", "docker", "podman"] {
            let g = for_tool(id).unwrap_or_else(|| panic!("{id}"));
            assert!(!g.windows.is_empty() && !g.linux.is_empty(), "{id}");
            assert!(!g.windows.contains("sudo"), "{id}: never admin on Windows");
        }
        assert!(for_tool("nothing").is_none());
        assert_eq!(container_engine().then, "env_plan");
    }
}
