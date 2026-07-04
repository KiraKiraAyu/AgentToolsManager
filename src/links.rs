use std::path::{Path, PathBuf};

use color_eyre::eyre::{Result, bail};
use serde::Serialize;

use crate::paths::{SURFACE_DIRS, append_log};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Serialize)]
pub enum ToolTarget {
    Claude,
    Codex,
    Gemini,
}

impl ToolTarget {
    pub fn name(&self) -> &str {
        match self {
            Self::Claude => "Claude",
            Self::Codex => "Codex",
            Self::Gemini => "Gemini",
        }
    }

    pub fn link_specs(&self, home: &Path, surface: &Path) -> Vec<LinkSpec> {
        match self {
            Self::Claude => client_specs(*self, home, ".claude", surface),
            Self::Codex => client_specs(*self, home, ".codex", surface),
            Self::Gemini => client_specs(*self, home, ".gemini/config", surface),
        }
    }
}

fn client_specs(tool: ToolTarget, home: &Path, client_dir: &str, surface: &Path) -> Vec<LinkSpec> {
    SURFACE_DIRS
        .iter()
        .map(|dir| LinkSpec {
            tool,
            link_path: home.join(client_dir).join(dir),
            target_path: surface.join(dir),
        })
        .collect()
}

#[derive(Clone, Debug, Serialize)]
pub struct LinkSpec {
    pub tool: ToolTarget,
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
        vec![ToolTarget::Claude, ToolTarget::Codex, ToolTarget::Gemini]
    } else {
        tools.to_vec()
    };

    let mut specs = Vec::new();
    for tool in selected {
        specs.extend(tool.link_specs(home, surface));
    }
    specs
}

pub fn inspect_links(surface: &Path, home: &Path) -> Vec<LinkStatus> {
    specs_for(surface, home, &[])
        .into_iter()
        .map(|spec| inspect_spec(&spec))
        .collect()
}

pub fn ensure_silent_missing_links(surface: &Path, home: &Path) -> Result<()> {
    let specs = specs_for(surface, home, &[]);
    for spec in specs {
        let status = inspect_spec(&spec);
        if status.state == LinkState::Missing || status.state == LinkState::Broken {
            if let Some(parent) = spec.link_path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            if spec.link_path.symlink_metadata().is_ok() {
                #[cfg(unix)]
                let _ = std::fs::remove_file(&spec.link_path);
                #[cfg(windows)]
                {
                    if spec.link_path.is_dir() {
                        let _ = std::fs::remove_dir(&spec.link_path);
                    } else {
                        let _ = std::fs::remove_file(&spec.link_path);
                    }
                }
            }
            create_dir_symlink(&spec.target_path, &spec.link_path)?;
        }
    }
    Ok(())
}

pub fn repair_link(spec: &LinkSpec) -> Result<()> {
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
            {
                if meta.is_dir() {
                    std::fs::remove_dir(&spec.link_path)?;
                } else {
                    std::fs::remove_file(&spec.link_path)?;
                }
            }
        } else {
            std::fs::remove_file(&spec.link_path)?;
        }
    }

    if let Some(parent) = spec.link_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    create_dir_symlink(&spec.target_path, &spec.link_path)?;

    Ok(())
}

pub fn ensure_links(surface: &Path, home: &Path, tools: &[ToolTarget]) -> Result<Vec<LinkReport>> {
    let specs = specs_for(surface, home, tools);
    let mut reports = Vec::with_capacity(specs.len());

    for spec in specs {
        if !spec.target_path.exists() {
            bail!("target does not exist: {}", spec.target_path.display());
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
                    #[cfg(unix)]
                    let _ = std::fs::remove_file(&spec.link_path);
                    #[cfg(windows)]
                    {
                        if spec.link_path.is_dir() {
                            let _ = std::fs::remove_dir(&spec.link_path);
                        } else {
                            let _ = std::fs::remove_file(&spec.link_path);
                        }
                    }
                }
                create_dir_symlink(&spec.target_path, &spec.link_path)?;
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
            "Updated directory symlinks",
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
fn create_dir_symlink(target: &Path, link: &Path) -> Result<()> {
    std::os::unix::fs::symlink(target, link)?;
    Ok(())
}

#[cfg(windows)]
fn create_dir_symlink(target: &Path, link: &Path) -> Result<()> {
    std::os::windows::fs::symlink_dir(target, link)?;
    Ok(())
}
