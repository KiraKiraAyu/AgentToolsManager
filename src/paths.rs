use std::path::{Component, Path, PathBuf};

use chrono::Utc;
use color_eyre::eyre::{Result, bail, eyre};
use directories::BaseDirs;

pub const SURFACE_DIRS: &[&str] = &["agents", "skills", "hooks", "rules"];
pub const HOME_OVERRIDE_ENV: &str = "AGENT_TOOLS_HOME";

pub const INIT_ITEMS: &[&str] = &[
    "agents",
    "skills",
    "hooks",
    "rules",
    "mcp-servers.json",
    "AGENTS.md",
];

pub fn home_dir() -> Result<PathBuf> {
    if let Some(home) = std::env::var_os(HOME_OVERRIDE_ENV).filter(|value| !value.is_empty()) {
        let home = PathBuf::from(home);
        return if home.is_absolute() {
            Ok(home)
        } else {
            Ok(std::env::current_dir()?.join(home))
        };
    }
    BaseDirs::new()
        .map(|dirs| dirs.home_dir().to_path_buf())
        .ok_or_else(|| eyre!("failed to locate the home directory"))
}

pub fn default_surface() -> Result<PathBuf> {
    Ok(home_dir()?.join(".agent-tools"))
}

pub fn expand_tilde(path: PathBuf) -> Result<PathBuf> {
    let raw = path.to_string_lossy();
    if raw == "~" {
        return home_dir();
    }
    if let Some(rest) = raw.strip_prefix("~/") {
        return Ok(home_dir()?.join(rest));
    }
    Ok(path)
}

pub fn resolve_surface(path: Option<PathBuf>) -> Result<PathBuf> {
    let path = match path {
        Some(path) => expand_tilde(path),
        None => default_surface(),
    }?;
    if path.is_absolute() {
        Ok(path)
    } else {
        Ok(std::env::current_dir()?.join(path))
    }
}

pub fn timestamp_slug() -> String {
    Utc::now().format("%Y-%m-%dT%H-%M-%S-%3fZ").to_string()
}

pub fn safe_relative_path(input: &Path) -> Result<PathBuf> {
    if input.as_os_str().is_empty() {
        bail!("entry name cannot be empty");
    }

    let mut output = PathBuf::new();
    for component in input.components() {
        match component {
            Component::Normal(part) => output.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                bail!("entry path must be relative and must not contain '..'");
            }
        }
    }

    if output.as_os_str().is_empty() {
        bail!("entry name cannot be empty");
    }

    Ok(output)
}

pub fn append_log(surface: &Path, title: &str, body: &str) -> Result<()> {
    std::fs::create_dir_all(surface)?;
    let log_path = surface.join("LOGS.md");
    let entry = format!(
        "\n## {} - {title}\n\n{body}\n",
        chrono::Utc::now().to_rfc3339()
    );
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_path)?
        .write_all(entry.as_bytes())?;
    Ok(())
}

use std::io::Write;
