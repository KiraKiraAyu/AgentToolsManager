use std::fmt;
use std::path::{Path, PathBuf};

use color_eyre::eyre::{Result, bail};
use serde::Serialize;

use crate::paths::{append_log, safe_relative_path, timestamp_slug};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub enum DisableKind {
    Agents,
    Skills,
    Hooks,
    Rules,
    Mcp,
}

impl DisableKind {
    #[must_use]
    pub fn directory(self) -> &'static str {
        match self {
            Self::Agents => "agents",
            Self::Skills => "skills",
            Self::Hooks => "hooks",
            Self::Rules => "rules",
            Self::Mcp => "mcp",
        }
    }
}

impl fmt::Display for DisableKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.directory())
    }
}

#[derive(Debug, Serialize)]
pub struct MoveReport {
    pub action: MoveAction,
    pub kind: DisableKind,
    pub name: String,
    pub source: PathBuf,
    pub destination: PathBuf,
}

#[derive(Debug, Serialize)]
pub enum MoveAction {
    Disabled,
    Enabled,
}

pub fn disable_entry(surface: &Path, kind: DisableKind, name: &Path) -> Result<MoveReport> {
    move_entry(surface, kind, name, MoveAction::Disabled)
}

pub fn enable_entry(surface: &Path, kind: DisableKind, name: &Path) -> Result<MoveReport> {
    move_entry(surface, kind, name, MoveAction::Enabled)
}

fn move_entry(
    surface: &Path,
    kind: DisableKind,
    name: &Path,
    action: MoveAction,
) -> Result<MoveReport> {
    let safe_name = safe_relative_path(name)?;
    let active_base = surface.join(kind.directory());
    let disable_base = surface.join("disabled").join(kind.directory());

    let (source, mut destination) = match action {
        MoveAction::Disabled => (active_base.join(&safe_name), disable_base.join(&safe_name)),
        MoveAction::Enabled => (disable_base.join(&safe_name), active_base.join(&safe_name)),
    };

    if !source.exists() {
        bail!("source entry does not exist: {}", source.display());
    }

    if destination.exists() {
        let duplicate_root = surface
            .join("disabled")
            .join("duplicates")
            .join(timestamp_slug())
            .join(kind.directory());
        destination = duplicate_root.join(&safe_name);
    }

    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::rename(&source, &destination)?;
    let verb = match action {
        MoveAction::Disabled => "Disabled",
        MoveAction::Enabled => "Enabled",
    };
    append_log(
        surface,
        &format!("{verb} {kind} entry"),
        &format!(
            "- `{}` -> `{}`",
            source.strip_prefix(surface).unwrap_or(&source).display(),
            destination
                .strip_prefix(surface)
                .unwrap_or(&destination)
                .display()
        ),
    )?;

    Ok(MoveReport {
        action,
        kind,
        name: safe_name.display().to_string(),
        source,
        destination,
    })
}
