use std::path::{Path, PathBuf};

use color_eyre::eyre::{Result, bail};
use serde::Serialize;

use crate::paths::{SURFACE_DIRS, append_log, timestamp_slug};

pub const SHARED_RULES_FILE: &str = "AGENTS.md";
const DEFAULT_SHARED_RULES: &str = "# Shared Agent Instructions\n";

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Serialize)]
pub enum ToolTarget {
    Claude,
    Codex,
    Gemini,
    Pi,
}

impl ToolTarget {
    pub const ALL: &[Self] = &[Self::Claude, Self::Codex, Self::Gemini, Self::Pi];

    pub fn from_index(index: usize) -> Option<Self> {
        Self::ALL.get(index).copied()
    }

    pub fn name(&self) -> &str {
        match self {
            Self::Claude => "Claude",
            Self::Codex => "Codex",
            Self::Gemini => "Gemini",
            Self::Pi => "Pi",
        }
    }

    pub fn managed_dirs(&self) -> &'static [&'static str] {
        match self {
            Self::Claude | Self::Codex | Self::Gemini => SURFACE_DIRS,
            Self::Pi => &["skills"],
        }
    }

    pub fn link_specs(&self, home: &Path, surface: &Path) -> Vec<LinkSpec> {
        let (client_dir, rules_file) = match self {
            Self::Claude => (".claude", "CLAUDE.md"),
            Self::Codex => (".codex", "AGENTS.md"),
            Self::Gemini => (".gemini/config", "GEMINI.md"),
            Self::Pi => (".pi/agent", "AGENTS.md"),
        };
        let mut specs = client_specs(*self, home, client_dir, surface, self.managed_dirs());
        specs.push(LinkSpec {
            tool: *self,
            kind: LinkKind::File,
            link_path: match self {
                Self::Gemini => home.join(".gemini").join(rules_file),
                _ => home.join(client_dir).join(rules_file),
            },
            target_path: surface.join(SHARED_RULES_FILE),
        });
        specs
    }

    fn slug(&self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::Gemini => "gemini",
            Self::Pi => "pi",
        }
    }
}

fn client_specs(
    tool: ToolTarget,
    home: &Path,
    client_dir: &str,
    surface: &Path,
    dirs: &[&str],
) -> Vec<LinkSpec> {
    dirs.iter()
        .map(|dir| LinkSpec {
            tool,
            kind: LinkKind::Directory,
            link_path: home.join(client_dir).join(dir),
            target_path: surface.join(dir),
        })
        .collect()
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub enum LinkKind {
    Directory,
    File,
}

#[derive(Clone, Debug, Serialize)]
pub struct LinkSpec {
    pub tool: ToolTarget,
    pub kind: LinkKind,
    pub link_path: PathBuf,
    pub target_path: PathBuf,
}

#[derive(Clone, Debug, Serialize)]
pub struct LinkReport {
    pub spec: LinkSpec,
    pub action: LinkAction,
}

#[derive(Clone, Debug, Serialize)]
pub enum LinkAction {
    Created,
    Repaired,
    SkippedCorrect,
}

#[derive(Clone, Debug, Serialize)]
pub struct LinkStatus {
    pub tool: ToolTarget,
    pub kind: LinkKind,
    pub link_path: PathBuf,
    pub expected_target: PathBuf,
    pub actual_target: Option<PathBuf>,
    pub state: LinkState,
    pub existing_count: Option<usize>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub enum LinkState {
    Correct,
    Missing,
    WrongTarget,
    NotSymlink,
    Broken,
}

pub fn specs_for(surface: &Path, home: &Path, tools: &[ToolTarget]) -> Vec<LinkSpec> {
    let selected = if tools.is_empty() {
        ToolTarget::ALL.to_vec()
    } else {
        tools.to_vec()
    };

    let mut specs = Vec::new();
    for tool in selected {
        specs.extend(tool.link_specs(home, surface));
    }
    specs
}

pub fn rule_specs_for(surface: &Path, home: &Path, tools: &[ToolTarget]) -> Vec<LinkSpec> {
    specs_for(surface, home, tools)
        .into_iter()
        .filter(|spec| spec.kind == LinkKind::File)
        .collect()
}

pub fn ensure_shared_rules_file(surface: &Path) -> Result<PathBuf> {
    std::fs::create_dir_all(surface)?;
    let path = surface.join(SHARED_RULES_FILE);
    if !path.exists() {
        std::fs::write(&path, DEFAULT_SHARED_RULES)?;
    } else if !path.is_file() {
        bail!("shared rules path is not a file: {}", path.display());
    }
    Ok(path)
}

pub fn prepare_shared_rules_file(surface: &Path, specs: &[LinkSpec]) -> Result<PathBuf> {
    let path = ensure_shared_rules_file(surface)?;
    if std::fs::read_to_string(&path)? != DEFAULT_SHARED_RULES {
        return Ok(path);
    }

    let mut imported = Vec::<(ToolTarget, String)>::new();
    for spec in specs.iter().filter(|spec| spec.kind == LinkKind::File) {
        let Ok(metadata) = spec.link_path.symlink_metadata() else {
            continue;
        };
        if metadata.file_type().is_symlink() || !metadata.is_file() {
            continue;
        }
        let content = std::fs::read_to_string(&spec.link_path)?;
        if content.trim().is_empty()
            || content == DEFAULT_SHARED_RULES
            || imported.iter().any(|(_, existing)| existing == &content)
        {
            continue;
        }
        imported.push((spec.tool, content));
    }

    match imported.as_slice() {
        [] => {}
        [(_, content)] => std::fs::write(&path, content)?,
        _ => {
            let mut merged = String::from(DEFAULT_SHARED_RULES);
            for (tool, content) in imported {
                merged.push_str(&format!("\n## Imported from {}\n\n", tool.name()));
                merged.push_str(content.trim());
                merged.push('\n');
            }
            std::fs::write(&path, merged)?;
        }
    }
    Ok(path)
}

pub fn inspect_links(surface: &Path, home: &Path) -> Vec<LinkStatus> {
    specs_for(surface, home, &[])
        .into_iter()
        .map(|spec| inspect_spec(&spec))
        .collect()
}

pub fn ensure_silent_missing_links(surface: &Path, home: &Path) -> Result<()> {
    cleanup_obsolete_links(surface, home, &[])?;
    let _ = ensure_shared_rules_file(surface);
    let specs = specs_for(surface, home, &[]);
    for spec in specs {
        if !spec.target_path.exists() {
            continue;
        }
        let status = inspect_spec(&spec);
        if status.state == LinkState::Missing || status.state == LinkState::Broken {
            if let Some(parent) = spec.link_path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            if spec.link_path.symlink_metadata().is_ok() {
                let _ = remove_symlink(&spec);
            }
            create_symlink(&spec)?;
        }
    }
    Ok(())
}

pub fn cleanup_obsolete_links(surface: &Path, home: &Path, tools: &[ToolTarget]) -> Result<()> {
    let selected = if tools.is_empty() {
        ToolTarget::ALL
    } else {
        tools
    };

    for tool in selected {
        let client_dir = match tool {
            ToolTarget::Claude => ".claude",
            ToolTarget::Codex => ".codex",
            ToolTarget::Gemini => ".gemini/config",
            ToolTarget::Pi => ".pi/agent",
        };
        let managed = tool.managed_dirs();
        for dir in SURFACE_DIRS {
            if !managed.contains(dir) {
                let link_path = home.join(client_dir).join(dir);
                let target_path = surface.join(dir);
                remove_symlink_if_pointing_to(&link_path, &target_path, LinkKind::Directory)?;
            }
        }
    }
    Ok(())
}

fn remove_symlink_if_pointing_to(
    link_path: &Path,
    expected_target: &Path,
    kind: LinkKind,
) -> Result<()> {
    let Ok(meta) = link_path.symlink_metadata() else {
        return Ok(());
    };
    if !meta.file_type().is_symlink() {
        return Ok(());
    }

    let should_remove = match std::fs::read_link(link_path) {
        Ok(actual) => {
            actual == expected_target
                || actual.canonicalize().ok() == expected_target.canonicalize().ok()
                || !actual.exists()
        }
        Err(_) => true,
    };

    if should_remove {
        #[cfg(unix)]
        std::fs::remove_file(link_path)?;
        #[cfg(windows)]
        {
            match kind {
                LinkKind::Directory => {
                    if std::fs::remove_dir(link_path).is_err() {
                        let _ = std::fs::remove_file(link_path);
                    }
                }
                LinkKind::File => {
                    if std::fs::remove_file(link_path).is_err() {
                        let _ = std::fs::remove_dir(link_path);
                    }
                }
            }
        }
    }
    Ok(())
}

pub fn repair_link(spec: &LinkSpec) -> Result<()> {
    if spec.kind == LinkKind::File {
        return repair_file_link(spec);
    }

    let metadata = spec.link_path.symlink_metadata().ok();
    if let Some(meta) = metadata {
        if meta.is_dir() && !meta.file_type().is_symlink() {
            std::fs::create_dir_all(&spec.target_path)?;
            for entry in std::fs::read_dir(&spec.link_path)? {
                let entry = entry?;
                let file_name = entry.file_name();
                let dest = spec.target_path.join(&file_name);
                if dest.exists() {
                    if dest.is_dir() {
                        std::fs::remove_dir_all(&dest)?;
                    } else {
                        std::fs::remove_file(&dest)?;
                    }
                }
                std::fs::rename(entry.path(), dest)?;
            }
            std::fs::remove_dir(&spec.link_path)?;
        } else if meta.file_type().is_symlink() {
            if let Ok(actual) = std::fs::read_link(&spec.link_path) {
                let should_migrate =
                    actual.exists() && actual.is_dir() && actual != spec.target_path;
                if should_migrate {
                    std::fs::create_dir_all(&spec.target_path)?;
                    for entry in std::fs::read_dir(&actual)? {
                        let entry = entry?;
                        let file_name = entry.file_name();
                        let dest = spec.target_path.join(&file_name);
                        if dest.exists() {
                            if dest.is_dir() {
                                std::fs::remove_dir_all(&dest)?;
                            } else {
                                std::fs::remove_file(&dest)?;
                            }
                        }
                        std::fs::rename(entry.path(), dest)?;
                    }
                }
            }
            #[cfg(unix)]
            std::fs::remove_file(&spec.link_path)?;
            #[cfg(windows)]
            remove_symlink(spec)?;
        } else {
            std::fs::remove_file(&spec.link_path)?;
        }
    }

    if let Some(parent) = spec.link_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    create_symlink(spec)?;

    Ok(())
}

fn repair_file_link(spec: &LinkSpec) -> Result<()> {
    if !spec.target_path.is_file() {
        bail!(
            "shared rules target is not a file: {}",
            spec.target_path.display()
        );
    }

    let mut backup_path = None;
    if let Ok(metadata) = spec.link_path.symlink_metadata() {
        if metadata.file_type().is_symlink() {
            remove_symlink(spec)?;
        } else {
            let surface = spec.target_path.parent().ok_or_else(|| {
                color_eyre::eyre::eyre!(
                    "shared rules target has no parent: {}",
                    spec.target_path.display()
                )
            })?;
            let file_name = spec.link_path.file_name().ok_or_else(|| {
                color_eyre::eyre::eyre!("rules link has no file name: {}", spec.link_path.display())
            })?;
            let backup = surface
                .join("disabled")
                .join("link-backups")
                .join(timestamp_slug())
                .join(spec.tool.slug())
                .join(file_name);
            if let Some(parent) = backup.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::rename(&spec.link_path, &backup)?;
            backup_path = Some(backup);
        }
    }

    if let Some(parent) = spec.link_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    if let Err(error) = create_symlink(spec) {
        if let Some(backup) = backup_path {
            let _ = std::fs::rename(backup, &spec.link_path);
        }
        return Err(error);
    }
    Ok(())
}

pub fn ensure_links(surface: &Path, home: &Path, tools: &[ToolTarget]) -> Result<Vec<LinkReport>> {
    cleanup_obsolete_links(surface, home, tools)?;
    let specs = specs_for(surface, home, tools);
    prepare_shared_rules_file(surface, &specs)?;
    ensure_specs(surface, specs)
}

pub fn ensure_rule_links(
    surface: &Path,
    home: &Path,
    tools: &[ToolTarget],
) -> Result<Vec<LinkReport>> {
    let specs = rule_specs_for(surface, home, tools);
    prepare_shared_rules_file(surface, &specs)?;
    ensure_specs(surface, specs)
}

pub fn ensure_rule_links_from_shared(
    surface: &Path,
    home: &Path,
    tools: &[ToolTarget],
) -> Result<Vec<LinkReport>> {
    ensure_shared_rules_file(surface)?;
    let specs = rule_specs_for(surface, home, tools);
    ensure_specs(surface, specs)
}

fn ensure_specs(surface: &Path, specs: Vec<LinkSpec>) -> Result<Vec<LinkReport>> {
    let mut reports = Vec::with_capacity(specs.len());

    for spec in specs {
        if !spec.target_path.exists() {
            bail!("target does not exist: {}", spec.target_path.display());
        }
        match spec.kind {
            LinkKind::Directory if !spec.target_path.is_dir() => {
                bail!(
                    "directory target is not a directory: {}",
                    spec.target_path.display()
                );
            }
            LinkKind::File if !spec.target_path.is_file() => {
                bail!("file target is not a file: {}", spec.target_path.display());
            }
            _ => {}
        }

        let status = inspect_spec(&spec);
        match status.state {
            LinkState::Correct => reports.push(LinkReport {
                spec,
                action: LinkAction::SkippedCorrect,
            }),
            LinkState::Missing | LinkState::Broken => {
                if let Some(parent) = spec.link_path.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                if spec.link_path.symlink_metadata().is_ok() {
                    let _ = remove_symlink(&spec);
                }
                create_symlink(&spec)?;
                reports.push(LinkReport {
                    spec,
                    action: LinkAction::Created,
                });
            }
            LinkState::WrongTarget | LinkState::NotSymlink => {
                repair_link(&spec)?;
                reports.push(LinkReport {
                    spec,
                    action: LinkAction::Repaired,
                });
            }
        }
    }

    if !reports.is_empty() {
        append_log(
            surface,
            "Updated managed symlinks",
            &format_link_reports(&reports),
        )?;
    }

    Ok(reports)
}

fn inspect_spec(spec: &LinkSpec) -> LinkStatus {
    let metadata = match spec.link_path.symlink_metadata() {
        Ok(metadata) => metadata,
        Err(_) => {
            return LinkStatus {
                tool: spec.tool,
                kind: spec.kind,
                link_path: spec.link_path.clone(),
                expected_target: spec.target_path.clone(),
                actual_target: None,
                state: LinkState::Missing,
                existing_count: None,
            };
        }
    };

    let existing_count = if metadata.is_dir() && !metadata.file_type().is_symlink() {
        std::fs::read_dir(&spec.link_path)
            .map(|rd| {
                rd.filter_map(|e| e.ok())
                    .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
                    .count()
            })
            .ok()
    } else if metadata.file_type().is_symlink() {
        if let Ok(actual) = std::fs::read_link(&spec.link_path) {
            if actual.is_dir() {
                std::fs::read_dir(&actual)
                    .map(|rd| {
                        rd.filter_map(|e| e.ok())
                            .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
                            .count()
                    })
                    .ok()
            } else {
                None
            }
        } else {
            None
        }
    } else {
        None
    };

    if !metadata.file_type().is_symlink() {
        return LinkStatus {
            tool: spec.tool,
            kind: spec.kind,
            link_path: spec.link_path.clone(),
            expected_target: spec.target_path.clone(),
            actual_target: None,
            state: LinkState::NotSymlink,
            existing_count,
        };
    }

    let actual = match std::fs::read_link(&spec.link_path) {
        Ok(path) => path,
        Err(_) => {
            return LinkStatus {
                tool: spec.tool,
                kind: spec.kind,
                link_path: spec.link_path.clone(),
                expected_target: spec.target_path.clone(),
                actual_target: None,
                state: LinkState::Broken,
                existing_count,
            };
        }
    };

    let state = if actual == spec.target_path {
        LinkState::Correct
    } else if !actual.exists() {
        LinkState::Broken
    } else {
        LinkState::WrongTarget
    };

    LinkStatus {
        tool: spec.tool,
        kind: spec.kind,
        link_path: spec.link_path.clone(),
        expected_target: spec.target_path.clone(),
        actual_target: Some(actual),
        state,
        existing_count,
    }
}

pub fn format_link_reports(reports: &[LinkReport]) -> String {
    let mut output = String::new();
    for report in reports {
        output.push_str(&format!(
            "- {:?}: `{}` -> `{}` ({:?})\n",
            report.spec.tool,
            report.spec.link_path.display(),
            report.spec.target_path.display(),
            report.action
        ));
    }
    output
}

#[cfg(unix)]
fn create_symlink(spec: &LinkSpec) -> Result<()> {
    std::os::unix::fs::symlink(&spec.target_path, &spec.link_path)?;
    Ok(())
}

#[cfg(windows)]
fn create_symlink(spec: &LinkSpec) -> Result<()> {
    match spec.kind {
        LinkKind::Directory => {
            std::os::windows::fs::symlink_dir(&spec.target_path, &spec.link_path)?;
        }
        LinkKind::File => {
            std::os::windows::fs::symlink_file(&spec.target_path, &spec.link_path)?;
        }
    }
    Ok(())
}

#[cfg(unix)]
fn remove_symlink(spec: &LinkSpec) -> Result<()> {
    std::fs::remove_file(&spec.link_path)?;
    Ok(())
}

#[cfg(windows)]
fn remove_symlink(spec: &LinkSpec) -> Result<()> {
    match spec.kind {
        LinkKind::Directory => std::fs::remove_dir(&spec.link_path)?,
        LinkKind::File => std::fs::remove_file(&spec.link_path)?,
    }
    Ok(())
}
