use std::fs;
use std::path::Path;

use agent_tools_manager::disable::{DisableKind, disable_entry, enable_entry};
use agent_tools_manager::links::{LinkKind, ToolTarget, ensure_rule_links, rule_specs_for};

use agent_tools_manager::paths::{SURFACE_DIRS, safe_relative_path};
use agent_tools_manager::rules::{inspect as inspect_rules, select_source};
use agent_tools_manager::status::inspect_surface;
use assert_cmd::Command;
use predicates::str::contains;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use tempfile::TempDir;

static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

struct HomeOverride(Option<std::ffi::OsString>);

impl HomeOverride {
    fn set(path: &Path) -> Self {
        let previous = std::env::var_os(agent_tools_manager::paths::HOME_OVERRIDE_ENV);
        unsafe {
            std::env::set_var(agent_tools_manager::paths::HOME_OVERRIDE_ENV, path);
        }
        Self(previous)
    }
}

impl Drop for HomeOverride {
    fn drop(&mut self) {
        unsafe {
            if let Some(previous) = self.0.take() {
                std::env::set_var(agent_tools_manager::paths::HOME_OVERRIDE_ENV, previous);
            } else {
                std::env::remove_var(agent_tools_manager::paths::HOME_OVERRIDE_ENV);
            }
        }
    }
}

#[test]
fn safe_relative_path_rejects_parent_traversal() {
    let result = safe_relative_path(Path::new("../skills"));
    assert!(result.is_err());
}

#[test]
fn global_rule_specs_use_each_clients_expected_file_name() {
    let surface = Path::new("surface");
    let home = Path::new("home");
    let specs = rule_specs_for(surface, home, &[]);

    assert_eq!(specs.len(), 4);
    assert!(specs.iter().all(|spec| spec.kind == LinkKind::File));
    assert!(
        specs
            .iter()
            .all(|spec| spec.target_path == surface.join("AGENTS.md"))
    );
    assert!(
        specs
            .iter()
            .any(|spec| spec.link_path == home.join(".claude/CLAUDE.md"))
    );
    assert!(
        specs
            .iter()
            .any(|spec| spec.link_path == home.join(".codex/AGENTS.md"))
    );
    assert!(
        specs
            .iter()
            .any(|spec| spec.link_path == home.join(".gemini/GEMINI.md"))
    );
    assert!(
        specs
            .iter()
            .any(|spec| spec.link_path == home.join(".pi/agent/AGENTS.md"))
    );
}

#[test]
fn unify_rules_backs_up_an_existing_client_rule_file() -> color_eyre::eyre::Result<()> {
    let temp = TempDir::new()?;
    let surface = temp.path().join("surface");
    let home = temp.path().join("home");
    fs::create_dir_all(&surface)?;
    fs::create_dir_all(home.join(".claude"))?;
    fs::write(surface.join("AGENTS.md"), "shared rules\n")?;
    fs::write(home.join(".claude/CLAUDE.md"), "old Claude rules\n")?;

    let reports = ensure_rule_links(&surface, &home, &[ToolTarget::Claude])?;
    assert_eq!(reports.len(), 1);

    let client_rules = home.join(".claude/CLAUDE.md");
    assert!(
        fs::symlink_metadata(&client_rules)?
            .file_type()
            .is_symlink()
    );
    assert_eq!(fs::read_link(&client_rules)?, surface.join("AGENTS.md"));
    assert_eq!(fs::read_to_string(&client_rules)?, "shared rules\n");

    let backup_root = surface.join("disabled/link-backups");
    let timestamp_dir = fs::read_dir(backup_root)?
        .next()
        .expect("a timestamped backup directory")?
        .path();
    assert_eq!(
        fs::read_to_string(timestamp_dir.join("claude/CLAUDE.md"))?,
        "old Claude rules\n"
    );
    Ok(())
}

#[test]
fn unify_rules_merges_distinct_existing_rule_files() -> color_eyre::eyre::Result<()> {
    let temp = TempDir::new()?;
    let surface = temp.path().join("surface");
    let home = temp.path().join("home");
    fs::create_dir_all(home.join(".claude"))?;
    fs::create_dir_all(home.join(".codex"))?;
    fs::create_dir_all(home.join(".gemini"))?;
    fs::write(home.join(".claude/CLAUDE.md"), "Claude rule\n")?;
    fs::write(home.join(".codex/AGENTS.md"), "Shared second rule\n")?;
    fs::write(home.join(".gemini/GEMINI.md"), "Shared second rule\n")?;

    ensure_rule_links(&surface, &home, &[])?;

    let shared = fs::read_to_string(surface.join("AGENTS.md"))?;
    assert!(shared.contains("## Imported from Claude\n\nClaude rule"));
    assert!(shared.contains("## Imported from Codex\n\nShared second rule"));
    assert!(!shared.contains("## Imported from Gemini"));
    Ok(())
}

#[test]
fn selecting_a_rule_source_replaces_all_client_versions() -> color_eyre::eyre::Result<()> {
    let temp = TempDir::new()?;
    let surface = temp.path().join("surface");
    let home = temp.path().join("home");
    fs::create_dir_all(&surface)?;
    fs::create_dir_all(home.join(".claude"))?;
    fs::create_dir_all(home.join(".codex"))?;
    fs::create_dir_all(home.join(".gemini"))?;
    fs::create_dir_all(home.join(".pi/agent"))?;
    fs::write(surface.join("AGENTS.md"), "old shared rule\n")?;
    fs::write(home.join(".claude/CLAUDE.md"), "Claude rule\n")?;
    fs::write(home.join(".codex/AGENTS.md"), "Codex rule\n")?;
    fs::write(home.join(".gemini/GEMINI.md"), "Claude rule\n")?;
    fs::write(home.join(".pi/agent/AGENTS.md"), "Claude rule\n")?;

    let before = inspect_rules(&surface, &home);
    assert!(!before.consistent);
    assert_eq!(before.distinct_versions, 2);

    select_source(&surface, &home, ToolTarget::Codex)?;

    assert_eq!(
        fs::read_to_string(surface.join("AGENTS.md"))?,
        "Codex rule\n"
    );
    for path in [
        home.join(".claude/CLAUDE.md"),
        home.join(".codex/AGENTS.md"),
        home.join(".gemini/GEMINI.md"),
        home.join(".pi/agent/AGENTS.md"),
    ] {
        assert!(fs::symlink_metadata(&path)?.file_type().is_symlink());
        assert_eq!(fs::read_to_string(path)?, "Codex rule\n");
    }
    assert!(inspect_rules(&surface, &home).consistent);
    Ok(())
}

#[test]
fn selecting_a_rule_source_rolls_back_every_client_on_failure() -> color_eyre::eyre::Result<()> {
    let temp = TempDir::new()?;
    let surface = temp.path().join("surface");
    let home = temp.path().join("home");
    fs::create_dir_all(&surface)?;
    fs::create_dir_all(home.join(".claude"))?;
    fs::create_dir_all(home.join(".gemini"))?;
    fs::create_dir_all(home.join(".pi/agent"))?;
    fs::write(surface.join("AGENTS.md"), "old shared rule\n")?;
    fs::write(home.join(".claude/CLAUDE.md"), "Claude rule\n")?;
    fs::write(home.join(".codex"), "parent path blocker\n")?;
    fs::write(home.join(".gemini/GEMINI.md"), "Gemini rule\n")?;
    fs::write(home.join(".pi/agent/AGENTS.md"), "Pi rule\n")?;

    assert!(select_source(&surface, &home, ToolTarget::Claude).is_err());

    assert_eq!(
        fs::read_to_string(surface.join("AGENTS.md"))?,
        "old shared rule\n"
    );
    assert_eq!(
        fs::read_to_string(home.join(".claude/CLAUDE.md"))?,
        "Claude rule\n"
    );
    assert!(
        !fs::symlink_metadata(home.join(".claude/CLAUDE.md"))?
            .file_type()
            .is_symlink()
    );
    assert_eq!(
        fs::read_to_string(home.join(".gemini/GEMINI.md"))?,
        "Gemini rule\n"
    );
    assert_eq!(
        fs::read_to_string(home.join(".pi/agent/AGENTS.md"))?,
        "Pi rule\n"
    );
    assert_eq!(
        fs::read_to_string(home.join(".codex"))?,
        "parent path blocker\n"
    );
    Ok(())
}

#[test]
fn relative_surface_paths_are_resolved_from_the_current_directory() -> color_eyre::eyre::Result<()>
{
    let relative = std::path::PathBuf::from("relative-surface");
    assert_eq!(
        agent_tools_manager::paths::resolve_surface(Some(relative.clone()))?,
        std::env::current_dir()?.join(relative)
    );
    Ok(())
}

#[test]
fn tui_rules_tab_renders_detected_mismatch() -> color_eyre::eyre::Result<()> {
    let _lock = ENV_LOCK.lock().unwrap();
    let temp = TempDir::new()?;
    let surface = temp.path().join("surface");
    let home = temp.path().join("home");
    fs::create_dir_all(&surface)?;
    fs::create_dir_all(home.join(".claude"))?;
    fs::create_dir_all(home.join(".codex"))?;
    fs::create_dir_all(home.join(".gemini"))?;
    fs::create_dir_all(home.join(".pi/agent"))?;
    fs::write(surface.join("AGENTS.md"), "shared rule\n")?;
    fs::write(home.join(".claude/CLAUDE.md"), "Claude rule\n")?;
    fs::write(home.join(".codex/AGENTS.md"), "Codex rule\n")?;
    fs::write(home.join(".gemini/GEMINI.md"), "Gemini rule\n")?;
    fs::write(home.join(".pi/agent/AGENTS.md"), "Pi rule\n")?;
    let _home = HomeOverride::set(&home);

    let status = inspect_surface(&surface)?;
    let mut app = agent_tools_manager::tui::app::App {
        surface,
        status,
        tab: agent_tools_manager::tui::app::RULES_TAB,
        active_modal: agent_tools_manager::tui::app::ActiveModal::None,
        overview_dir_index: 0,
        overview_entry_index: 0,
        disabled_entry_index: 0,
        unsynced_entry_index: 0,
        overview_pane_focused: agent_tools_manager::tui::app::Pane::Left,
        links_dir_index: 0,
        links_entry_index: 0,
        links_pane_focused: agent_tools_manager::tui::app::Pane::Left,
        rules_source_index: 0,
        show_descriptions: true,
        overview_dir_list_state: Default::default(),
        overview_enabled_list_state: Default::default(),
        overview_disabled_list_state: Default::default(),
        overview_unsynced_list_state: Default::default(),
        links_tool_list_state: Default::default(),
        links_detail_list_state: Default::default(),
        rules_source_list_state: Default::default(),
    };
    let backend = TestBackend::new(120, 32);
    let mut terminal = Terminal::new(backend)?;
    terminal.draw(|frame| agent_tools_manager::tui::render::render(frame, &mut app))?;

    let rendered = terminal
        .backend()
        .buffer()
        .content()
        .iter()
        .map(|cell| cell.symbol())
        .collect::<String>();
    assert!(rendered.contains("Mismatch detected"));
    assert!(rendered.contains("Claude"));
    assert!(rendered.contains("Codex"));
    assert!(rendered.contains("Gemini"));
    assert!(rendered.contains("Pi"));
    Ok(())
}

#[test]
fn cli_unify_rules_creates_the_shared_file_and_client_link() -> color_eyre::eyre::Result<()> {
    let temp = TempDir::new()?;
    let surface = temp.path().join("surface");
    let home = temp.path().join("home");
    fs::create_dir_all(home.join(".claude"))?;
    fs::write(home.join(".claude/CLAUDE.md"), "preserved rule\n")?;

    let mut cmd = Command::cargo_bin("AgentToolsManager")?;
    cmd.env(agent_tools_manager::paths::HOME_OVERRIDE_ENV, &home)
        .arg("--surface")
        .arg(&surface)
        .arg("unify-rules")
        .arg("--tool")
        .arg("claude")
        .assert()
        .success()
        .stdout(contains("CLAUDE.md"));

    assert_eq!(
        fs::read_to_string(surface.join("AGENTS.md"))?,
        "preserved rule\n"
    );
    assert_eq!(
        fs::read_link(home.join(".claude/CLAUDE.md"))?,
        surface.join("AGENTS.md")
    );
    Ok(())
}

#[test]
fn cli_unify_rules_creates_pi_link() -> color_eyre::eyre::Result<()> {
    let temp = TempDir::new()?;
    let surface = temp.path().join("surface");
    let home = temp.path().join("home");
    fs::create_dir_all(home.join(".pi/agent"))?;
    fs::write(home.join(".pi/agent/AGENTS.md"), "pi rule\n")?;

    let mut cmd = Command::cargo_bin("AgentToolsManager")?;
    cmd.env(agent_tools_manager::paths::HOME_OVERRIDE_ENV, &home)
        .arg("--surface")
        .arg(&surface)
        .arg("unify-rules")
        .arg("--tool")
        .arg("pi")
        .assert()
        .success()
        .stdout(contains("AGENTS.md"));

    assert_eq!(
        fs::read_to_string(surface.join("AGENTS.md"))?,
        "pi rule\n"
    );
    assert_eq!(
        fs::read_link(home.join(".pi/agent/AGENTS.md"))?,
        surface.join("AGENTS.md")
    );
    Ok(())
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
    let _home = HomeOverride::set(&fake_home);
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
    let _home = HomeOverride::set(&fake_home);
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
    let _home = HomeOverride::set(&fake_home);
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
        rules_source_index: 0,
        show_descriptions: true,
        overview_dir_list_state: Default::default(),
        overview_enabled_list_state: Default::default(),
        overview_disabled_list_state: Default::default(),
        overview_unsynced_list_state: Default::default(),
        links_tool_list_state: Default::default(),
        links_detail_list_state: Default::default(),
        rules_source_list_state: Default::default(),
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

    let _home = HomeOverride::set(&fake_home);

    let mut new_active_servers = std::collections::BTreeMap::new();
    new_active_servers.insert("github".to_owned(), serde_json::json!({"command": "npx"}));

    agent_tools_manager::mcp::sync_client_configs(&new_active_servers)?;

    // Check Claude config
    let claude_file = fake_home.join(".claude.json");
    assert!(claude_file.exists());
    let claude_content = fs::read_to_string(claude_file)?;
    assert!(claude_content.contains("github"));

    // Check Gemini config
    let gemini_file = fake_home.join(".gemini/config/mcp_config.json");
    assert!(gemini_file.exists());
    let gemini_content = fs::read_to_string(gemini_file)?;
    assert!(gemini_content.contains("github"));

    // Check Codex config
    let codex_file = fake_home.join(".codex/config.toml");
    assert!(codex_file.exists());
    let codex_content = fs::read_to_string(codex_file)?;
    assert!(codex_content.contains("github"));

    // Check Pi config
    let pi_file = fake_home.join(".pi/agent/mcp.json");
    assert!(pi_file.exists());
    let pi_content = fs::read_to_string(pi_file)?;
    assert!(pi_content.contains("github"));

    Ok(())
}

#[test]
fn startup_sync_adds_only_missing_mcp_servers() -> color_eyre::eyre::Result<()> {
    let _lock = ENV_LOCK.lock().unwrap();
    let temp = TempDir::new()?;
    let fake_home = temp.path().join("fake_home");
    fs::create_dir_all(fake_home.join(".codex"))?;
    let _home = HomeOverride::set(&fake_home);

    let surface = temp.path().join("surface");
    fs::create_dir_all(&surface)?;
    fs::write(
        surface.join("mcp-servers.json"),
        r#"{"mcpServers":{"github":{"command":"npx"}}}"#,
    )?;
    fs::write(
        fake_home.join(".codex/config.toml"),
        "model = \"gpt-5\"\n\n[mcp_servers.local]\ncommand = \"local\"\n",
    )?;
    fs::write(
        fake_home.join(".claude.json"),
        r#"{"mcpServers":{"local":{"command":"local"}}}"#,
    )?;

    agent_tools_manager::mcp::sync_missing_surface_mcp_servers(&surface)?;

    let codex: toml::Value =
        toml::from_str(&fs::read_to_string(fake_home.join(".codex/config.toml"))?)?;
    assert!(
        codex
            .get("mcp_servers")
            .and_then(|v| v.get("local"))
            .is_some()
    );
    assert!(
        codex
            .get("mcp_servers")
            .and_then(|v| v.get("github"))
            .is_some()
    );
    assert_eq!(
        codex.get("model").and_then(toml::Value::as_str),
        Some("gpt-5")
    );

    let claude: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(fake_home.join(".claude.json"))?)?;
    assert!(
        claude
            .get("mcpServers")
            .and_then(|v| v.get("local"))
            .is_some()
    );
    assert!(
        claude
            .get("mcpServers")
            .and_then(|v| v.get("github"))
            .is_some()
    );

    let gemini: serde_json::Value = serde_json::from_str(&fs::read_to_string(
        fake_home.join(".gemini/config/mcp_config.json"),
    )?)?;
    assert!(
        gemini
            .get("mcpServers")
            .and_then(|v| v.get("github"))
            .is_some()
    );

    let pi: serde_json::Value = serde_json::from_str(&fs::read_to_string(
        fake_home.join(".pi/agent/mcp.json"),
    )?)?;
    assert!(
        pi
            .get("mcpServers")
            .and_then(|v| v.get("github"))
            .is_some()
    );

    Ok(())
}

#[test]
fn detect_and_sync_unsynced_mcp_servers() -> color_eyre::eyre::Result<()> {
    let _lock = ENV_LOCK.lock().unwrap();
    let temp = TempDir::new()?;
    let fake_home = temp.path().join("fake_home");
    fs::create_dir_all(&fake_home)?;

    let _home = HomeOverride::set(&fake_home);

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
fn detect_and_sync_unsynced_mcp_servers_from_pi() -> color_eyre::eyre::Result<()> {
    let _lock = ENV_LOCK.lock().unwrap();
    let temp = TempDir::new()?;
    let fake_home = temp.path().join("fake_home");
    fs::create_dir_all(fake_home.join(".pi/agent"))?;

    let _home = HomeOverride::set(&fake_home);

    let surface = temp.path().join("surface");
    fs::create_dir_all(&surface)?;

    for dir in SURFACE_DIRS {
        fs::create_dir_all(surface.join(dir))?;
    }
    fs::write(surface.join("mcp-servers.json"), r#"{"mcpServers":{}}"#)?;
    fs::create_dir_all(surface.join("disabled"))?;
    fs::write(
        surface.join("disabled/mcp-servers.json"),
        r#"{"mcpServers":{}}"#,
    )?;

    // Create a mock external config in ~/.pi/agent/mcp.json
    let pi_file = fake_home.join(".pi/agent/mcp.json");
    fs::write(
        &pi_file,
        r#"{
  "mcpServers": {
    "pi-server": {
      "command": "python",
      "args": ["server.py"]
    }
  }
}
"#,
    )?;

    // Check if detected as unsynced
    let status = inspect_surface(&surface)?;
    assert_eq!(status.mcp.unsynced_servers.len(), 1);
    let (name, sources, config) = &status.mcp.unsynced_servers[0];
    assert_eq!(name, "pi-server");
    assert_eq!(sources, &vec!["Pi".to_owned()]);
    assert_eq!(config.get("command").unwrap().as_str().unwrap(), "python");

    // Import/sync it
    agent_tools_manager::mcp::import_unsynced_server(&surface, name, config.clone())?;

    let updated_status = inspect_surface(&surface)?;
    assert!(
        updated_status
            .mcp
            .candidate_servers
            .contains(&"pi-server".to_owned())
    );
    assert_eq!(updated_status.mcp.unsynced_servers.len(), 0);

    Ok(())
}

#[test]
fn execute_delete_removes_mcp_servers() -> color_eyre::eyre::Result<()> {
    let _lock = ENV_LOCK.lock().unwrap();
    let temp = TempDir::new()?;
    let fake_home = temp.path().join("fake_home");
    fs::create_dir_all(&fake_home)?;

    let _home = HomeOverride::set(&fake_home);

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
        rules_source_index: 0,
        show_descriptions: true,
        overview_dir_list_state: Default::default(),
        overview_enabled_list_state: Default::default(),
        overview_disabled_list_state: Default::default(),
        overview_unsynced_list_state: Default::default(),
        links_tool_list_state: Default::default(),
        links_detail_list_state: Default::default(),
        rules_source_list_state: Default::default(),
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
        kind: agent_tools_manager::links::LinkKind::Directory,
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

#[test]
fn frontmatter_description_extracts_plain_value() -> color_eyre::eyre::Result<()> {
    let temp = TempDir::new()?;
    let file = temp.path().join("SKILL.md");
    fs::write(
        &file,
        "---\nname: demo\ndescription: Does useful things\n---\n# Demo\n",
    )?;

    let description = agent_tools_manager::descriptions::frontmatter_description(&file);
    assert_eq!(description.as_deref(), Some("Does useful things"));
    Ok(())
}

#[test]
fn frontmatter_description_strips_quotes() -> color_eyre::eyre::Result<()> {
    let temp = TempDir::new()?;
    let file = temp.path().join("agent.md");
    fs::write(
        &file,
        "---\nname: demo\ndescription: \"Quoted: with colon\"\n---\nbody\n",
    )?;

    let description = agent_tools_manager::descriptions::frontmatter_description(&file);
    assert_eq!(description.as_deref(), Some("Quoted: with colon"));
    Ok(())
}

#[test]
fn frontmatter_description_returns_none_without_frontmatter() -> color_eyre::eyre::Result<()> {
    let temp = TempDir::new()?;
    let file = temp.path().join("plain.md");
    fs::write(&file, "# Just a title\n\ndescription: not frontmatter\n")?;

    assert_eq!(
        agent_tools_manager::descriptions::frontmatter_description(&file),
        None
    );
    Ok(())
}

#[test]
fn entry_description_reads_skill_md_and_agent_md() -> color_eyre::eyre::Result<()> {
    let temp = TempDir::new()?;
    let root = temp.path();

    let skill_dir = root.join("skills").join("my-skill");
    fs::create_dir_all(&skill_dir)?;
    fs::write(
        skill_dir.join("SKILL.md"),
        "---\ndescription: Skill summary\n---\n",
    )?;

    let agents_dir = root.join("agents");
    fs::create_dir_all(&agents_dir)?;
    fs::write(
        agents_dir.join("my-agent.md"),
        "---\ndescription: Agent summary\n---\n",
    )?;

    assert_eq!(
        agent_tools_manager::descriptions::entry_description(root, "skills", "my-skill").as_deref(),
        Some("Skill summary")
    );
    assert_eq!(
        agent_tools_manager::descriptions::entry_description(root, "agents", "my-agent.md")
            .as_deref(),
        Some("Agent summary")
    );
    assert_eq!(
        agent_tools_manager::descriptions::entry_description(root, "hooks", "my-agent.md"),
        None
    );
    Ok(())
}

#[test]
fn mcp_server_description_prefers_description_field() {
    let config = serde_json::json!({
        "command": "npx",
        "args": ["-y", "some-server"],
        "description": "A helpful server"
    });
    assert_eq!(
        agent_tools_manager::descriptions::mcp_server_description(&config).as_deref(),
        Some("A helpful server")
    );
}

#[test]
fn mcp_server_description_falls_back_to_command() {
    let config = serde_json::json!({
        "command": "npx",
        "args": ["-y", "some-server"]
    });
    assert_eq!(
        agent_tools_manager::descriptions::mcp_server_description(&config).as_deref(),
        Some("npx -y some-server")
    );
}

#[test]
fn mcp_server_description_falls_back_to_url() {
    let config = serde_json::json!({"url": "https://example.com/mcp"});
    assert_eq!(
        agent_tools_manager::descriptions::mcp_server_description(&config).as_deref(),
        Some("https://example.com/mcp")
    );
}

#[test]
fn inspect_surface_collects_descriptions_for_skills_agents_and_mcp() -> color_eyre::eyre::Result<()>
{
    let _lock = ENV_LOCK.lock().unwrap();
    let temp = TempDir::new()?;
    let surface = temp.path().join("surface");
    let home = temp.path().join("home");
    fs::create_dir_all(&home)?;
    let _home = HomeOverride::set(&home);

    let skill_dir = surface.join("skills").join("my-skill");
    fs::create_dir_all(&skill_dir)?;
    fs::write(
        skill_dir.join("SKILL.md"),
        "---\ndescription: Skill summary\n---\n",
    )?;

    let agents_dir = surface.join("agents");
    fs::create_dir_all(&agents_dir)?;
    fs::write(
        agents_dir.join("my-agent.md"),
        "---\ndescription: Agent summary\n---\n",
    )?;

    fs::write(
        surface.join("mcp-servers.json"),
        r#"{"mcpServers":{"server-a":{"command":"node","args":["srv.js"]}}}"#,
    )?;

    let status = inspect_surface(&surface)?;

    let skills = status
        .directories
        .iter()
        .find(|dir| dir.name == "skills")
        .expect("skills directory");
    let skill_index = skills
        .entry_names
        .iter()
        .position(|name| name == "my-skill")
        .expect("my-skill entry");
    assert_eq!(
        skills.entry_descriptions[skill_index].as_deref(),
        Some("Skill summary")
    );

    let agents = status
        .directories
        .iter()
        .find(|dir| dir.name == "agents")
        .expect("agents directory");
    let agent_index = agents
        .entry_names
        .iter()
        .position(|name| name == "my-agent.md")
        .expect("my-agent.md entry");
    assert_eq!(
        agents.entry_descriptions[agent_index].as_deref(),
        Some("Agent summary")
    );

    assert_eq!(
        status
            .mcp
            .server_descriptions
            .get("server-a")
            .map(String::as_str),
        Some("node srv.js")
    );
    Ok(())
}

#[test]
fn tui_overview_shows_descriptions_by_default_and_hides_when_toggled_off()
-> color_eyre::eyre::Result<()> {
    let _lock = ENV_LOCK.lock().unwrap();
    let temp = TempDir::new()?;
    let surface = temp.path().join("surface");
    let home = temp.path().join("home");
    fs::create_dir_all(&home)?;
    let _home = HomeOverride::set(&home);

    let skill_dir = surface.join("skills").join("my-skill");
    fs::create_dir_all(&skill_dir)?;
    fs::write(
        skill_dir.join("SKILL.md"),
        "---\ndescription: Skill summary visible\n---\n",
    )?;

    let status = inspect_surface(&surface)?;
    let skills_index = status
        .directories
        .iter()
        .position(|dir| dir.name == "skills")
        .expect("skills directory");

    let mut app = agent_tools_manager::tui::app::App {
        surface: surface.clone(),
        status,
        tab: agent_tools_manager::tui::app::OVERVIEW_TAB,
        active_modal: agent_tools_manager::tui::app::ActiveModal::None,
        overview_dir_index: skills_index,
        overview_entry_index: 0,
        disabled_entry_index: 0,
        unsynced_entry_index: 0,
        overview_pane_focused: agent_tools_manager::tui::app::Pane::Middle,
        links_dir_index: 0,
        links_entry_index: 0,
        links_pane_focused: agent_tools_manager::tui::app::Pane::Left,
        rules_source_index: 0,
        show_descriptions: true,
        overview_dir_list_state: Default::default(),
        overview_enabled_list_state: Default::default(),
        overview_disabled_list_state: Default::default(),
        overview_unsynced_list_state: Default::default(),
        links_tool_list_state: Default::default(),
        links_detail_list_state: Default::default(),
        rules_source_list_state: Default::default(),
    };

    let render_text =
        |app: &mut agent_tools_manager::tui::app::App| -> color_eyre::eyre::Result<String> {
            let backend = TestBackend::new(140, 40);
            let mut terminal = Terminal::new(backend)?;
            terminal.draw(|frame| agent_tools_manager::tui::render::render(frame, app))?;
            Ok(terminal
                .backend()
                .buffer()
                .content()
                .iter()
                .map(|cell| cell.symbol())
                .collect::<String>())
        };

    let shown = render_text(&mut app)?;
    assert!(
        shown.contains("Skill summary visible"),
        "expected description to be rendered by default"
    );

    app.show_descriptions = false;
    let hidden = render_text(&mut app)?;
    assert!(
        !hidden.contains("Skill summary visible"),
        "expected description to be hidden when toggled off"
    );
    Ok(())
}

#[test]
fn tui_overview_wraps_long_descriptions_without_indent() -> color_eyre::eyre::Result<()> {
    let _lock = ENV_LOCK.lock().unwrap();
    let temp = TempDir::new()?;
    let surface = temp.path().join("surface");
    let home = temp.path().join("home");
    fs::create_dir_all(&home)?;
    let _home = HomeOverride::set(&home);

    let skill_dir = surface.join("skills").join("alpha-skill");
    fs::create_dir_all(&skill_dir)?;
    fs::write(
        skill_dir.join("SKILL.md"),
        "---\ndescription: alpha beta gamma delta epsilon zeta eta theta\n---\n",
    )?;

    let status = inspect_surface(&surface)?;
    let skills_index = status
        .directories
        .iter()
        .position(|dir| dir.name == "skills")
        .expect("skills directory");

    let mut app = agent_tools_manager::tui::app::App {
        surface: surface.clone(),
        status,
        tab: agent_tools_manager::tui::app::OVERVIEW_TAB,
        active_modal: agent_tools_manager::tui::app::ActiveModal::None,
        overview_dir_index: skills_index,
        overview_entry_index: 0,
        disabled_entry_index: 0,
        unsynced_entry_index: 0,
        overview_pane_focused: agent_tools_manager::tui::app::Pane::Middle,
        links_dir_index: 0,
        links_entry_index: 0,
        links_pane_focused: agent_tools_manager::tui::app::Pane::Left,
        rules_source_index: 0,
        show_descriptions: true,
        overview_dir_list_state: Default::default(),
        overview_enabled_list_state: Default::default(),
        overview_disabled_list_state: Default::default(),
        overview_unsynced_list_state: Default::default(),
        links_tool_list_state: Default::default(),
        links_detail_list_state: Default::default(),
        rules_source_list_state: Default::default(),
    };

    let width = 80;
    let backend = TestBackend::new(width, 40);
    let mut terminal = Terminal::new(backend)?;
    terminal.draw(|frame| agent_tools_manager::tui::render::render(frame, &mut app))?;

    let buffer = terminal.backend().buffer();
    let rows = (0..40)
        .map(|y| {
            (0..width)
                .map(|x| buffer.cell((x, y)).map(|cell| cell.symbol()).unwrap_or(" "))
                .collect::<String>()
        })
        .collect::<Vec<_>>();

    // The long description must wrap: both segments appear, on different rows
    let first_row = rows
        .iter()
        .position(|row| row.contains("alpha beta gamma delta"))
        .expect("first wrapped segment");
    let second_row = rows
        .iter()
        .position(|row| row.contains("epsilon zeta eta theta"))
        .expect("second wrapped segment");
    assert_ne!(first_row, second_row, "description should wrap to two rows");

    // The description must align with the entry name (no extra indent)
    let name_row = rows
        .iter()
        .find(|row| row.contains("alpha-skill"))
        .expect("entry name row");
    let name_x = name_row.find("alpha-skill").expect("name column");
    let desc_x = rows[first_row]
        .find("alpha beta gamma delta")
        .expect("description column");
    assert_eq!(
        name_x, desc_x,
        "description should start at the same column as the entry name"
    );
    Ok(())
}

#[test]
fn pi_link_specs_only_include_supported_skills_directory_and_rules() {
    let surface = Path::new("surface");
    let home = Path::new("home");
    let specs = ToolTarget::Pi.link_specs(home, surface);

    assert_eq!(specs.len(), 2);
    let dir_specs: Vec<_> = specs
        .iter()
        .filter(|s| s.kind == LinkKind::Directory)
        .collect();
    let file_specs: Vec<_> = specs.iter().filter(|s| s.kind == LinkKind::File).collect();

    assert_eq!(dir_specs.len(), 1);
    assert_eq!(dir_specs[0].link_path, home.join(".pi/agent/skills"));
    assert_eq!(dir_specs[0].target_path, surface.join("skills"));

    assert_eq!(file_specs.len(), 1);
    assert_eq!(file_specs[0].link_path, home.join(".pi/agent/AGENTS.md"));
    assert_eq!(file_specs[0].target_path, surface.join("AGENTS.md"));
}

#[test]
fn cleanup_obsolete_links_removes_unsupported_pi_symlinks() -> color_eyre::eyre::Result<()> {
    let temp = TempDir::new()?;
    let surface = temp.path().join("surface");
    let home = temp.path().join("home");
    for dir in SURFACE_DIRS {
        fs::create_dir_all(surface.join(dir))?;
    }
    fs::create_dir_all(home.join(".pi/agent"))?;

    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(surface.join("hooks"), home.join(".pi/agent/hooks"))?;
        std::os::unix::fs::symlink(surface.join("agents"), home.join(".pi/agent/agents"))?;
        std::os::unix::fs::symlink(surface.join("rules"), home.join(".pi/agent/rules"))?;
    }
    #[cfg(windows)]
    {
        std::os::windows::fs::symlink_dir(surface.join("hooks"), home.join(".pi/agent/hooks"))?;
        std::os::windows::fs::symlink_dir(surface.join("agents"), home.join(".pi/agent/agents"))?;
        std::os::windows::fs::symlink_dir(surface.join("rules"), home.join(".pi/agent/rules"))?;
    }

    assert!(home.join(".pi/agent/hooks").symlink_metadata().is_ok());
    assert!(home.join(".pi/agent/agents").symlink_metadata().is_ok());
    assert!(home.join(".pi/agent/rules").symlink_metadata().is_ok());

    agent_tools_manager::links::ensure_silent_missing_links(&surface, &home)?;

    // Legacy unsupported symlinks must be removed
    assert!(home.join(".pi/agent/hooks").symlink_metadata().is_err());
    assert!(home.join(".pi/agent/agents").symlink_metadata().is_err());
    assert!(home.join(".pi/agent/rules").symlink_metadata().is_err());

    // Supported links (skills, AGENTS.md) must be created
    assert!(home.join(".pi/agent/skills").symlink_metadata().is_ok());
    assert!(home.join(".pi/agent/AGENTS.md").symlink_metadata().is_ok());

    Ok(())
}
