use std::path::{Path, PathBuf};

use color_eyre::eyre::{Result, bail};
use serde::Serialize;

use crate::paths::{INIT_ITEMS, append_log, timestamp_slug};

#[derive(Debug, Serialize)]
pub struct InitReport {
    pub source: PathBuf,
    pub surface: PathBuf,
    pub copied: Vec<String>,
    pub skipped_missing: Vec<String>,
    pub skipped_existing: Vec<String>,
    pub backed_up: Vec<String>,
}

pub fn init_surface(source: &Path, surface: &Path, replace: bool) -> Result<InitReport> {
    if !source.exists() {
        bail!("source does not exist: {}", source.display());
    }

    let mut report = InitReport {
        source: source.to_path_buf(),
        surface: surface.to_path_buf(),
        copied: Vec::new(),
        skipped_missing: Vec::new(),
        skipped_existing: Vec::new(),
        backed_up: Vec::new(),
    };

    std::fs::create_dir_all(surface)?;

    for item in INIT_ITEMS {
        let src = source.join(item);
        let dst = surface.join(item);

        if !src.exists() {
            report.skipped_missing.push((*item).to_owned());
            continue;
        }

        if dst.exists() {
            if !replace {
                report.skipped_existing.push((*item).to_owned());
                continue;
            }
            let backup = surface
                .join("disabled")
                .join("init-backups")
                .join(timestamp_slug())
                .join(item);
            report.backed_up.push(backup.display().to_string());
            if let Some(parent) = backup.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::rename(&dst, backup)?;
        }

        report.copied.push((*item).to_owned());
        copy_path(&src, &dst)?;
    }

    append_log(
        surface,
        "Initialized Agent surface",
        &format!(
            "Source: `{}`\n\nCopied:\n{}",
            source.display(),
            bullet_list(&report.copied)
        ),
    )?;

    Ok(report)
}

fn copy_path(source: &Path, destination: &Path) -> Result<()> {
    if source.is_dir() {
        copy_dir_all(source, destination)?;
    } else {
        if let Some(parent) = destination.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::copy(source, destination)?;
    }
    Ok(())
}

fn copy_dir_all(source: &Path, destination: &Path) -> Result<()> {
    std::fs::create_dir_all(destination)?;
    for entry in std::fs::read_dir(source)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        let target = destination.join(entry.file_name());
        if ty.is_dir() {
            copy_dir_all(&entry.path(), &target)?;
        } else if ty.is_file() {
            std::fs::copy(entry.path(), target)?;
        } else if ty.is_symlink() {
            let link_target = std::fs::read_link(entry.path())?;
            create_symlink(&link_target, &target, link_target.is_dir())?;
        }
    }
    Ok(())
}

fn bullet_list(items: &[String]) -> String {
    if items.is_empty() {
        return "- none\n".to_owned();
    }
    items
        .iter()
        .map(|item| format!("- `{item}`\n"))
        .collect::<String>()
}

#[cfg(unix)]
fn create_symlink(source: &Path, destination: &Path, _is_dir: bool) -> Result<()> {
    std::os::unix::fs::symlink(source, destination)?;
    Ok(())
}

#[cfg(windows)]
fn create_symlink(source: &Path, destination: &Path, is_dir: bool) -> Result<()> {
    if is_dir {
        std::os::windows::fs::symlink_dir(source, destination)?;
    } else {
        std::os::windows::fs::symlink_file(source, destination)?;
    }
    Ok(())
}
