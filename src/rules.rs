use std::path::{Path, PathBuf};

use color_eyre::eyre::{Context, Result, bail};
use serde::Serialize;

use crate::links::{
    LinkReport, LinkSpec, ToolTarget, ensure_rule_links_from_shared, rule_specs_for,
};
use crate::paths::{append_log, timestamp_slug};

#[derive(Clone, Debug, Serialize)]
pub struct GlobalRulesStatus {
    pub shared_path: PathBuf,
    pub shared_exists: bool,
    pub consistent: bool,
    pub distinct_versions: usize,
    pub sources: Vec<RuleSourceStatus>,
}

impl GlobalRulesStatus {
    #[must_use]
    pub fn has_selectable_source(&self) -> bool {
        self.sources.iter().any(RuleSourceStatus::is_selectable)
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct RuleSourceStatus {
    pub tool: ToolTarget,
    pub path: PathBuf,
    pub exists: bool,
    pub readable: bool,
    pub managed_link: bool,
    pub matches_shared: bool,
    pub bytes: usize,
    pub lines: usize,
    #[serde(skip_serializing)]
    pub preview: String,
    pub error: Option<String>,
    #[serde(skip_serializing)]
    pub content: Option<String>,
}

impl RuleSourceStatus {
    #[must_use]
    pub fn is_selectable(&self) -> bool {
        self.content.is_some()
    }
}

pub fn inspect(surface: &Path, home: &Path) -> GlobalRulesStatus {
    let shared_path = surface.join(crate::links::SHARED_RULES_FILE);
    let shared_content = std::fs::read_to_string(&shared_path).ok();
    let sources = rule_specs_for(surface, home, &[])
        .into_iter()
        .map(|spec| {
            let metadata = spec.link_path.symlink_metadata();
            let exists = metadata.is_ok();
            let managed_link = metadata
                .as_ref()
                .ok()
                .filter(|metadata| metadata.file_type().is_symlink())
                .and_then(|_| std::fs::read_link(&spec.link_path).ok())
                .is_some_and(|target| target == shared_path);

            match std::fs::read_to_string(&spec.link_path) {
                Ok(content) => {
                    let bytes = content.len();
                    let lines = content.lines().count();
                    RuleSourceStatus {
                        tool: spec.tool,
                        path: spec.link_path,
                        exists,
                        readable: true,
                        managed_link,
                        matches_shared: shared_content.as_ref() == Some(&content),
                        bytes,
                        lines,
                        preview: content_preview(&content),
                        error: None,
                        content: Some(content),
                    }
                }
                Err(error) => RuleSourceStatus {
                    tool: spec.tool,
                    path: spec.link_path,
                    exists,
                    readable: false,
                    managed_link,
                    matches_shared: false,
                    bytes: 0,
                    lines: 0,
                    preview: String::new(),
                    error: Some(error.to_string()),
                    content: None,
                },
            }
        })
        .collect::<Vec<_>>();

    let mut distinct_contents = Vec::<&str>::new();
    for content in sources
        .iter()
        .filter_map(|source| source.content.as_deref())
    {
        if !distinct_contents.contains(&content) {
            distinct_contents.push(content);
        }
    }
    let consistent = sources.len() == ToolTarget::ALL.len()
        && sources.iter().all(RuleSourceStatus::is_selectable)
        && distinct_contents.len() == 1;

    GlobalRulesStatus {
        shared_path,
        shared_exists: shared_content.is_some(),
        consistent,
        distinct_versions: distinct_contents.len(),
        sources,
    }
}

pub fn select_source(surface: &Path, home: &Path, tool: ToolTarget) -> Result<Vec<LinkReport>> {
    let status = inspect(surface, home);
    let source = status
        .sources
        .iter()
        .find(|source| source.tool == tool)
        .ok_or_else(|| color_eyre::eyre::eyre!("rules source was not found for {}", tool.name()))?;
    let content = source.content.as_ref().ok_or_else(|| {
        color_eyre::eyre::eyre!(
            "{} global rules are missing or unreadable: {}",
            tool.name(),
            source.path.display()
        )
    })?;

    std::fs::create_dir_all(surface)?;
    let transaction = RuleLinkTransaction::capture(surface, home)?;
    let shared_path = surface.join(crate::links::SHARED_RULES_FILE);
    let shared_existed = shared_path.is_file();
    let backup_path = if shared_path.is_file() {
        let backup = surface
            .join("disabled")
            .join("link-backups")
            .join(timestamp_slug())
            .join("shared")
            .join(crate::links::SHARED_RULES_FILE);
        if let Some(parent) = backup.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::copy(&shared_path, &backup)?;
        Some(backup)
    } else {
        None
    };

    let result = (|| {
        std::fs::write(&shared_path, content).wrap_err_with(|| {
            format!(
                "failed to write selected rules to {}",
                shared_path.display()
            )
        })?;

        let reports = ensure_rule_links_from_shared(surface, home, &[])?;
        if !inspect(surface, home).consistent {
            bail!("global rule links were updated but the client contents are still inconsistent");
        }

        append_log(
            surface,
            "Selected global rules source",
            &format!(
                "Used {} rules from `{}` as the shared `AGENTS.md` source.",
                tool.name(),
                source.path.display()
            ),
        )?;
        Ok(reports)
    })();

    match result {
        Ok(reports) => {
            transaction.cleanup();
            Ok(reports)
        }
        Err(error) => {
            let rollback = transaction.rollback();
            let shared_rollback = if let Some(backup) = backup_path {
                std::fs::copy(backup, &shared_path).map(|_| ())
            } else if !shared_existed && shared_path.exists() {
                std::fs::remove_file(&shared_path)
            } else {
                Ok(())
            };
            if let Err(rollback_error) = rollback {
                return Err(error.wrap_err(format!("rules rollback failed: {rollback_error}")));
            }
            if let Err(rollback_error) = shared_rollback {
                return Err(
                    error.wrap_err(format!("shared rules rollback failed: {rollback_error}"))
                );
            }
            Err(error)
        }
    }
}

fn content_preview(content: &str) -> String {
    const MAX_CHARS: usize = 600;
    let mut chars = content.chars();
    let mut preview = chars.by_ref().take(MAX_CHARS).collect::<String>();
    if chars.next().is_some() {
        preview.push_str("\n...");
    }
    preview
}

struct RuleLinkTransaction {
    root: PathBuf,
    snapshots: Vec<RuleLinkSnapshot>,
}

struct RuleLinkSnapshot {
    spec: LinkSpec,
    original: RuleLinkOriginal,
}

enum RuleLinkOriginal {
    Missing,
    Symlink(PathBuf),
    File(PathBuf),
}

impl RuleLinkTransaction {
    fn capture(surface: &Path, home: &Path) -> Result<Self> {
        let root = surface
            .join("disabled")
            .join(".rule-transactions")
            .join(timestamp_slug());
        let mut snapshots = Vec::new();

        for spec in rule_specs_for(surface, home, &[]) {
            let original = match spec.link_path.symlink_metadata() {
                Ok(metadata) if metadata.file_type().is_symlink() => {
                    RuleLinkOriginal::Symlink(std::fs::read_link(&spec.link_path)?)
                }
                Ok(metadata) if metadata.is_file() => {
                    let snapshot =
                        root.join(spec.tool.name())
                            .join(spec.link_path.file_name().ok_or_else(|| {
                                color_eyre::eyre::eyre!("rules path has no file name")
                            })?);
                    if let Some(parent) = snapshot.parent() {
                        std::fs::create_dir_all(parent)?;
                    }
                    std::fs::copy(&spec.link_path, &snapshot)?;
                    RuleLinkOriginal::File(snapshot)
                }
                Ok(_) => bail!(
                    "rules path is neither a file nor a symlink: {}",
                    spec.link_path.display()
                ),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    RuleLinkOriginal::Missing
                }
                Err(error) => return Err(error.into()),
            };
            snapshots.push(RuleLinkSnapshot { spec, original });
        }

        Ok(Self { root, snapshots })
    }

    fn rollback(&self) -> Result<()> {
        for snapshot in self.snapshots.iter().rev() {
            remove_rule_path(&snapshot.spec.link_path)?;
            match &snapshot.original {
                RuleLinkOriginal::Missing => {}
                RuleLinkOriginal::Symlink(target) => {
                    if let Some(parent) = snapshot.spec.link_path.parent() {
                        std::fs::create_dir_all(parent)?;
                    }
                    create_file_symlink(target, &snapshot.spec.link_path)?;
                }
                RuleLinkOriginal::File(backup) => {
                    if let Some(parent) = snapshot.spec.link_path.parent() {
                        std::fs::create_dir_all(parent)?;
                    }
                    std::fs::copy(backup, &snapshot.spec.link_path)?;
                }
            }
        }
        self.cleanup();
        Ok(())
    }

    fn cleanup(&self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

impl Drop for RuleLinkTransaction {
    fn drop(&mut self) {
        self.cleanup();
    }
}

fn remove_rule_path(path: &Path) -> Result<()> {
    let Ok(metadata) = path.symlink_metadata() else {
        return Ok(());
    };
    if metadata.is_dir() && !metadata.file_type().is_symlink() {
        std::fs::remove_dir_all(path)?;
    } else {
        std::fs::remove_file(path)?;
    }
    Ok(())
}

#[cfg(unix)]
fn create_file_symlink(target: &Path, link: &Path) -> Result<()> {
    std::os::unix::fs::symlink(target, link)?;
    Ok(())
}

#[cfg(windows)]
fn create_file_symlink(target: &Path, link: &Path) -> Result<()> {
    std::os::windows::fs::symlink_file(target, link)?;
    Ok(())
}
