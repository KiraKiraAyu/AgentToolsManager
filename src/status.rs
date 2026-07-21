use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::Result;
use crate::links::{LinkStatus, ensure_shared_rules_file, inspect_links};
use crate::mcp::{McpStatus, inspect as inspect_mcp};
use crate::paths::{SURFACE_DIRS, home_dir};
use crate::rules::{GlobalRulesStatus, inspect as inspect_rules};

#[derive(Debug, Serialize, Clone)]
pub struct SurfaceStatus {
    pub surface: PathBuf,
    pub directories: Vec<DirectoryStatus>,
    pub disable: Vec<DirectoryStatus>,
    pub links: Vec<LinkStatus>,
    pub global_rules: GlobalRulesStatus,
    pub mcp: McpStatus,
    pub issues: Vec<String>,
}

#[derive(Debug, Serialize, Clone)]
pub struct DirectoryStatus {
    pub name: String,
    pub path: PathBuf,
    pub exists: bool,
    pub entries: usize,
    pub entry_names: Vec<String>,
    pub entry_descriptions: Vec<Option<String>>,
}

impl SurfaceStatus {
    #[must_use]
    pub fn has_issues(&self) -> bool {
        !self.issues.is_empty()
            || self
                .links
                .iter()
                .any(|link| !matches!(link.state, crate::links::LinkState::Correct))
            || !self.global_rules.consistent
            || !self.mcp.issues.is_empty()
    }
}

fn ensure_silent_surface_initialization(surface: &Path) -> Result<()> {
    // 1. Create surface and all standard directories
    std::fs::create_dir_all(surface)?;
    for dir in SURFACE_DIRS {
        std::fs::create_dir_all(surface.join(dir))?;
    }
    std::fs::create_dir_all(surface.join("disabled"))?;
    ensure_shared_rules_file(surface)?;

    // 2. Create standard active mcp file if missing
    let active_mcp = surface.join("mcp-servers.json");
    if !active_mcp.exists() {
        std::fs::write(&active_mcp, r#"{"mcpServers":{}}"#)?;
    }

    // 3. Create standard disabled mcp file if missing
    let disabled_mcp = surface.join("disabled/mcp-servers.json");
    if !disabled_mcp.exists() {
        std::fs::write(&disabled_mcp, r#"{"mcpServers":{}}"#)?;
    }

    Ok(())
}

pub fn inspect_surface(surface: &Path) -> Result<SurfaceStatus> {
    let _ = ensure_silent_surface_initialization(surface);
    let home = home_dir()?;
    let mut directories = SURFACE_DIRS
        .iter()
        .map(|dir| inspect_directory(surface, dir))
        .collect::<Result<Vec<_>>>()?;
    let mut disable = SURFACE_DIRS
        .iter()
        .map(|dir| inspect_directory(&surface.join("disabled"), dir))
        .collect::<Result<Vec<_>>>()?;
    let links = inspect_links(surface, &home);
    let global_rules = inspect_rules(surface, &home);
    let mcp = inspect_mcp(surface);

    // Append synthetic MCP directory statuses
    directories.push(DirectoryStatus {
        name: "mcp".to_owned(),
        path: surface.join("mcp-servers.json"),
        exists: true,
        entries: mcp.active_servers.len(),
        entry_names: mcp.active_servers.clone(),
        entry_descriptions: mcp
            .active_servers
            .iter()
            .map(|name| mcp.server_descriptions.get(name).cloned())
            .collect(),
    });

    disable.push(DirectoryStatus {
        name: "mcp".to_owned(),
        path: surface.join("disabled/mcp-servers.json"),
        exists: true,
        entries: mcp.candidate_servers.len(),
        entry_names: mcp.candidate_servers.clone(),
        entry_descriptions: mcp
            .candidate_servers
            .iter()
            .map(|name| mcp.server_descriptions.get(name).cloned())
            .collect(),
    });

    let mut issues = Vec::new();

    if !surface.exists() {
        issues.push(format!("surface does not exist: {}", surface.display()));
    }

    for dir in &directories {
        if dir.name != "mcp" && !dir.exists {
            issues.push(format!("missing surface directory: {}", dir.path.display()));
        }
    }

    Ok(SurfaceStatus {
        surface: surface.to_path_buf(),
        directories,
        disable,
        links,
        global_rules,
        mcp,
        issues,
    })
}

fn inspect_directory(root: &Path, name: &str) -> Result<DirectoryStatus> {
    let path = root.join(name);
    let exists = path.exists();
    let mut entry_names = Vec::new();
    if exists {
        for entry in std::fs::read_dir(&path)? {
            let entry = entry?;
            let file_name = entry.file_name();
            let file_name_str = file_name.to_string_lossy();
            if file_name_str.starts_with('.') {
                continue;
            }
            entry_names.push(file_name_str.into_owned());
        }
        entry_names.sort();
    }
    let entries = entry_names.len();
    let entry_descriptions = entry_names
        .iter()
        .map(|entry| crate::descriptions::entry_description(root, name, entry))
        .collect();
    Ok(DirectoryStatus {
        name: name.to_owned(),
        path,
        exists,
        entries,
        entry_names,
        entry_descriptions,
    })
}

pub fn format_status(status: &SurfaceStatus) -> String {
    let mut output = String::new();
    output.push_str(&format!("Surface: {}\n\n", status.surface.display()));
    output.push_str("Active directories:\n");
    for dir in &status.directories {
        output.push_str(&format!(
            "- {:12} {:>4} {}\n",
            dir.name,
            dir.entries,
            if dir.exists { "ok" } else { "missing" }
        ));
    }

    output.push_str("\nLinks:\n");
    for link in &status.links {
        output.push_str(&format!(
            "- {:?}: {} -> {} ({:?})\n",
            link.tool,
            link.link_path.display(),
            link.expected_target.display(),
            link.state
        ));
    }

    output.push_str("\nMCP:\n");
    output.push_str(&format!(
        "- active: {}\n",
        status.mcp.active_servers.join(", ")
    ));
    output.push_str(&format!(
        "- disabled: {}\n",
        status.mcp.candidate_servers.join(", ")
    ));

    output.push_str("\nGlobal rules:\n");
    output.push_str(&format!(
        "- consistent: {}\n",
        if status.global_rules.consistent {
            "yes"
        } else {
            "no"
        }
    ));
    for source in &status.global_rules.sources {
        output.push_str(&format!(
            "- {:8} {} ({})\n",
            source.tool.name(),
            source.path.display(),
            if source.readable {
                "readable"
            } else if source.exists {
                "unreadable"
            } else {
                "missing"
            }
        ));
    }

    if status.has_issues() {
        output.push_str("\nIssues:\n");
        for issue in &status.issues {
            output.push_str(&format!("- {issue}\n"));
        }
        for issue in &status.mcp.issues {
            output.push_str(&format!("- {issue}\n"));
        }
    }

    output
}
