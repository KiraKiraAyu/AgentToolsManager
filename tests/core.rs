use std::fs;
use std::path::Path;

use agent_tools_manager::disable::{DisableKind, disable_entry, enable_entry};

use agent_tools_manager::paths::{SURFACE_DIRS, safe_relative_path};
use agent_tools_manager::status::inspect_surface;
use assert_cmd::Command;
use predicates::str::contains;
use tempfile::TempDir;

static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
fn safe_relative_path_rejects_parent_traversal() {
    let result = safe_relative_path(Path::new("../skills"));
    assert!(result.is_err());
}

#[test]
fn disable_and_enable_round_trip() -> color_eyre::eyre::Result<()> {
    let temp = TempDir::new()?;
    let surface = temp.path();
    let skill_dir = surface.join("skills").join("demo-skill");
    fs::create_dir_all(&skill_dir)?;
    fs::write(skill_dir.join("SKILL.md"), "# Demo\n")?;

    let disabled = disable_entry(surface, DisableKind::Skills, Path::new("demo-skill"))?;
    assert!(!disabled.source.exists());
    assert!(disabled.destination.exists());

    let enabled = enable_entry(surface, DisableKind::Skills, Path::new("demo-skill"))?;
    assert!(!enabled.source.exists());
    assert!(enabled.destination.exists());
    assert!(surface.join("LOGS.md").exists());
    Ok(())
}

#[test]
fn cli_status_prints_surface_summary() -> color_eyre::eyre::Result<()> {
    let _lock = ENV_LOCK.lock().unwrap();
    let temp = TempDir::new()?;
    let fake_home = temp.path().join("fake_home");
    fs::create_dir_all(&fake_home)?;
    unsafe {
        std::env::set_var("HOME", &fake_home);
    }
    let surface = temp.path().join("Agent");
    for dir in SURFACE_DIRS {
        fs::create_dir_all(surface.join(dir))?;
    }
    fs::write(surface.join("mcp-servers.json"), r#"{"mcpServers":{}}"#)?;
    fs::create_dir_all(surface.join("disabled"))?;
    fs::write(
        surface.join("disabled/mcp-servers.json"),
        r#"{"mcpServers":{}}"#,
    )?;

    let mut cmd = Command::cargo_bin("AgentToolsManager")?;
    cmd.arg("--surface")
        .arg(&surface)
        .arg("status")
        .assert()
        .success()
        .stdout(contains("Active directories"))
        .stdout(contains("MCP"));
    Ok(())
}

#[test]
fn inspect_surface_lists_and_sorts_entries() -> color_eyre::eyre::Result<()> {
    let _lock = ENV_LOCK.lock().unwrap();
    let temp = TempDir::new()?;
    let fake_home = temp.path().join("fake_home");
    fs::create_dir_all(&fake_home)?;
    unsafe {
        std::env::set_var("HOME", &fake_home);
    }
    let surface = temp.path().join("Agent");
    for dir in SURFACE_DIRS {
        fs::create_dir_all(surface.join(dir))?;
    }

    // Create skills entries
    let skills_dir = surface.join("skills");
    fs::create_dir_all(skills_dir.join("zeta-skill"))?;
    fs::create_dir_all(skills_dir.join("alpha-skill"))?;
    fs::create_dir_all(skills_dir.join(".hidden-skill"))?;

    // Create dummy files for MCP
    fs::write(surface.join("mcp-servers.json"), r#"{"mcpServers":{}}"#)?;
    fs::create_dir_all(surface.join("disabled"))?;
    fs::write(
        surface.join("disabled/mcp-servers.json"),
        r#"{"mcpServers":{}}"#,
    )?;

    let status = inspect_surface(&surface)?;
    let skills_status = status
        .directories
        .iter()
        .find(|d| d.name == "skills")
        .unwrap();

    assert_eq!(skills_status.entries, 2);
    assert_eq!(
        skills_status.entry_names,
        vec!["alpha-skill".to_owned(), "zeta-skill".to_owned()]
    );
    Ok(())
}

#[test]
fn execute_delete_removes_active_and_disabled_entries() -> color_eyre::eyre::Result<()> {
    let _lock = ENV_LOCK.lock().unwrap();
    let temp = TempDir::new()?;
    let fake_home = temp.path().join("fake_home");
    fs::create_dir_all(&fake_home)?;
    unsafe {
        std::env::set_var("HOME", &fake_home);
    }
    let surface = temp.path();

    // Create an active skill
    let active_skill = surface.join("skills").join("active-demo");
    fs::create_dir_all(&active_skill)?;
    fs::write(active_skill.join("SKILL.md"), "demo")?;

    // Create an disabled skill
    let disabled_skill = surface
        .join("disabled")
        .join("skills")
        .join("disabled-demo");
    fs::create_dir_all(&disabled_skill)?;
    fs::write(disabled_skill.join("SKILL.md"), "demo")?;

    // Initialize standard surface directories so inspect_surface passes
    for dir in SURFACE_DIRS {
        fs::create_dir_all(surface.join(dir))?;
    }
    fs::write(surface.join("mcp-servers.json"), r#"{"mcpServers":{}}"#)?;
    fs::create_dir_all(surface.join("disabled"))?;
    fs::write(
        surface.join("disabled/mcp-servers.json"),
        r#"{"mcpServers":{}}"#,
    )?;

    let status = inspect_surface(surface)?;
    let mut app = agent_tools_manager::tui::app::App {
        surface: surface.to_path_buf(),
        status,
        tab: 0,
        active_modal: agent_tools_manager::tui::app::ActiveModal::None,
        overview_dir_index: 0,
        overview_entry_index: 0,
        disabled_entry_index: 0,
        unsynced_entry_index: 0,
        overview_pane_focused: agent_tools_manager::tui::app::Pane::Left,
        links_dir_index: 0,
        links_entry_index: 0,
        links_pane_focused: agent_tools_manager::tui::app::Pane::Left,
        overview_dir_list_state: Default::default(),
        overview_enabled_list_state: Default::default(),
        overview_disabled_list_state: Default::default(),
        overview_unsynced_list_state: Default::default(),
        links_tool_list_state: Default::default(),
        links_detail_list_state: Default::default(),
    };

    // Delete active skill
    agent_tools_manager::tui::actions::execute_delete(
        &mut app,
        DisableKind::Skills,
        "active-demo".to_owned(),
        false,
    )?;
    assert!(!active_skill.exists());

    // Delete disabled skill
    agent_tools_manager::tui::actions::execute_delete(
        &mut app,
        DisableKind::Skills,
        "disabled-demo".to_owned(),
        true,
    )?;
    assert!(!disabled_skill.exists());

    Ok(())
}

#[test]
fn sync_client_configs_writes_to_all_clients() -> color_eyre::eyre::Result<()> {
    let _lock = ENV_LOCK.lock().unwrap();
    let temp = TempDir::new()?;
    let fake_home = temp.path().join("fake_home");
    std::fs::create_dir_all(&fake_home)?;

    // Override HOME env var for this test
    unsafe {
        std::env::set_var("HOME", &fake_home);
    }

    let mut new_active_servers = std::collections::BTreeMap::new();
    new_active_servers.insert("github".to_owned(), serde_json::json!({"command": "npx"}));

    agent_tools_manager::mcp::sync_client_configs(&new_active_servers)?;

    // Check Claude config
    let claude_file = fake_home.join(".claude.json");
    assert!(claude_file.exists());
    let claude_content = fs::read_to_string(claude_file)?;
    assert!(claude_content.contains("github"));

    // Check Gemini config
    let gemini_file = fake_home.join(".gemini/settings.json");
    assert!(gemini_file.exists());
    let gemini_content = fs::read_to_string(gemini_file)?;
    assert!(gemini_content.contains("github"));

    // Check Codex config
    let codex_file = fake_home.join(".codex/config.toml");
    assert!(codex_file.exists());
    let codex_content = fs::read_to_string(codex_file)?;
    assert!(codex_content.contains("github"));

    Ok(())
}

#[test]
fn detect_and_sync_unsynced_mcp_servers() -> color_eyre::eyre::Result<()> {
    let _lock = ENV_LOCK.lock().unwrap();
    let temp = TempDir::new()?;
    let fake_home = temp.path().join("fake_home");
    fs::create_dir_all(&fake_home)?;

    // Override HOME env var for this test
    unsafe {
        std::env::set_var("HOME", &fake_home);
    }

    let surface = temp.path().join("surface");
    fs::create_dir_all(&surface)?;

    // Create standard directories and empty MCP files
    for dir in SURFACE_DIRS {
        fs::create_dir_all(surface.join(dir))?;
    }
    fs::write(surface.join("mcp-servers.json"), r#"{"mcpServers":{}}"#)?;
    fs::create_dir_all(surface.join("disabled"))?;
    fs::write(
        surface.join("disabled/mcp-servers.json"),
        r#"{"mcpServers":{}}"#,
    )?;

    // Create a mock external config in Claude.json
    let claude_file = fake_home.join(".claude.json");
    fs::write(
        &claude_file,
        r#"{
  "mcpServers": {
    "external-server": {
      "command": "node",
      "args": ["extra-arg"]
    }
  }
}
"#,
    )?;

    // Check if detected as unsynced
    let status = inspect_surface(&surface)?;
    assert_eq!(status.mcp.unsynced_servers.len(), 1);
    let (name, sources, config) = &status.mcp.unsynced_servers[0];
    assert_eq!(name, "external-server");
    assert_eq!(sources, &vec!["Claude".to_owned()]);
    assert_eq!(config.get("command").unwrap().as_str().unwrap(), "node");

    // Import/sync it
    agent_tools_manager::mcp::import_unsynced_server(&surface, name, config.clone())?;

    // Check that it's now in candidates
    let updated_status = inspect_surface(&surface)?;
    assert!(
        updated_status
            .mcp
            .candidate_servers
            .contains(&"external-server".to_owned())
    );
    assert_eq!(updated_status.mcp.unsynced_servers.len(), 0); // No longer unsynced

    Ok(())
}

#[test]
fn execute_delete_removes_mcp_servers() -> color_eyre::eyre::Result<()> {
    let _lock = ENV_LOCK.lock().unwrap();
    let temp = TempDir::new()?;
    let fake_home = temp.path().join("fake_home");
    fs::create_dir_all(&fake_home)?;

    // Override HOME env var for this test
    unsafe {
        std::env::set_var("HOME", &fake_home);
    }

    let surface = temp.path().join("surface");
    fs::create_dir_all(&surface)?;

    // Create standard directories and empty MCP files
    for dir in SURFACE_DIRS {
        fs::create_dir_all(surface.join(dir))?;
    }
    fs::write(
        surface.join("mcp-servers.json"),
        r#"{
  "mcpServers": {
    "server-a": {"command": "node"}
  }
}"#,
    )?;
    fs::create_dir_all(surface.join("disabled"))?;
    fs::write(
        surface.join("disabled/mcp-servers.json"),
        r#"{
  "mcpServers": {
    "server-b": {"command": "node"}
  }
}"#,
    )?;

    let status = inspect_surface(&surface)?;
    let mut app = agent_tools_manager::tui::app::App {
        surface: surface.to_path_buf(),
        status,
        tab: 0,
        active_modal: agent_tools_manager::tui::app::ActiveModal::None,
        overview_dir_index: 0,
        overview_entry_index: 0,
        disabled_entry_index: 0,
        unsynced_entry_index: 0,
        overview_pane_focused: agent_tools_manager::tui::app::Pane::Left,
        links_dir_index: 0,
        links_entry_index: 0,
        links_pane_focused: agent_tools_manager::tui::app::Pane::Left,
        overview_dir_list_state: Default::default(),
        overview_enabled_list_state: Default::default(),
        overview_disabled_list_state: Default::default(),
        overview_unsynced_list_state: Default::default(),
        links_tool_list_state: Default::default(),
        links_detail_list_state: Default::default(),
    };

    // Delete active server-a
    agent_tools_manager::tui::actions::execute_delete(
        &mut app,
        DisableKind::Mcp,
        "server-a".to_owned(),
        false,
    )?;

    // Check that it's no longer in active or candidate list
    let updated_status = inspect_surface(&surface)?;
    assert!(
        !updated_status
            .mcp
            .active_servers
            .contains(&"server-a".to_owned())
    );
    assert!(
        !updated_status
            .mcp
            .candidate_servers
            .contains(&"server-a".to_owned())
    );

    // But server-b should still be a candidate (Disabled)
    assert!(
        updated_status
            .mcp
            .candidate_servers
            .contains(&"server-b".to_owned())
    );

    Ok(())
}

#[test]
fn test_repair_link_migration_conflict() -> color_eyre::eyre::Result<()> {
    let temp = TempDir::new()?;
    let root = temp.path();

    let link_path = root.join("link_dir");
    let target_path = root.join("target_dir");

    fs::create_dir_all(&link_path)?;
    fs::create_dir_all(&target_path)?;

    // Create file A in link_path (to migrate)
    fs::write(link_path.join("file_a.txt"), "content_a_from_link")?;
    // Create file B in link_path (to conflict/overwrite)
    fs::write(link_path.join("file_b.txt"), "content_b_from_link")?;

    // Create file B in target_path (existing conflicting file)
    fs::write(target_path.join("file_b.txt"), "content_b_from_target")?;
    // Create file C in target_path (unrelated file)
    fs::write(target_path.join("file_c.txt"), "content_c")?;

    let spec = agent_tools_manager::links::LinkSpec {
        tool: agent_tools_manager::links::ToolTarget::Claude,
        link_path: link_path.clone(),
        target_path: target_path.clone(),
    };

    // Run repair_link
    agent_tools_manager::links::repair_link(&spec)?;

    // Verify link_path is now a symlink pointing to target_path
    let meta = fs::symlink_metadata(&link_path)?;
    assert!(meta.file_type().is_symlink());
    let actual_target = fs::read_link(&link_path)?;
    assert_eq!(actual_target, target_path);

    // Verify files in target_path
    let content_a = fs::read_to_string(target_path.join("file_a.txt"))?;
    assert_eq!(content_a, "content_a_from_link");

    let content_b = fs::read_to_string(target_path.join("file_b.txt"))?;
    assert_eq!(content_b, "content_b_from_link"); // Overwritten by migration

    let content_c = fs::read_to_string(target_path.join("file_c.txt"))?;
    assert_eq!(content_c, "content_c"); // Unchanged

    Ok(())
}
