use std::collections::BTreeMap;
use std::path::Path;

use color_eyre::eyre::{Result, eyre};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const ACTIVE_MCP_FILE: &str = "mcp-servers.json";
const DISABLE_MCP_FILE: &str = "disabled/mcp-servers.json";

#[derive(Clone, Debug, Default, Serialize)]
pub struct McpStatus {
    pub active_servers: Vec<String>,
    pub candidate_servers: Vec<String>,
    pub unsynced_servers: Vec<(String, Vec<String>, Value)>,
    pub server_descriptions: BTreeMap<String, String>,
    pub issues: Vec<String>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub(crate) struct McpConfig {
    #[serde(rename = "mcpServers", default)]
    pub(crate) mcp_servers: BTreeMap<String, Value>,
    #[serde(flatten)]
    pub(crate) extra: BTreeMap<String, Value>,
}

fn load_json_mcp_servers(path: &Path) -> Result<BTreeMap<String, Value>> {
    let raw = std::fs::read_to_string(path)?;
    let map: Value = serde_json::from_str(&raw)?;
    let servers = map
        .get("mcpServers")
        .and_then(|v| v.as_object())
        .ok_or_else(|| eyre!("Missing mcpServers"))?
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    Ok(servers)
}

fn load_toml_mcp_servers(path: &Path) -> Result<BTreeMap<String, Value>> {
    let raw = std::fs::read_to_string(path)?;
    let map: toml::Value = toml::from_str(&raw)?;
    let servers_table = map
        .get("mcp_servers")
        .and_then(|v| v.as_table())
        .ok_or_else(|| eyre!("Missing mcp_servers"))?;

    let mut servers = BTreeMap::new();
    for (k, v) in servers_table {
        let json_val = serde_json::to_value(v)?;
        servers.insert(k.clone(), json_val);
    }
    Ok(servers)
}

pub fn detect_unsynced_servers(
    active: &[String],
    candidates: &[String],
) -> Vec<(String, Vec<String>, Value)> {
    let mut unsynced = BTreeMap::new(); // name -> (Vec<source_name>, config_value)

    if let Ok(home) = crate::paths::home_dir() {
        let targets = vec![
            (home.join(".claude.json"), "Claude", true),
            (
                home.join(".gemini").join("config").join("mcp_config.json"),
                "Gemini",
                true,
            ),
            (home.join(".codex").join("config.toml"), "Codex", false),
            (home.join(".pi").join("agent").join("mcp.json"), "Pi", true),
        ];

        for (path, source, is_json) in targets {
            if !path.exists() {
                continue;
            }
            let servers_res = if is_json {
                load_json_mcp_servers(&path)
            } else {
                load_toml_mcp_servers(&path)
            };
            if let Ok(servers) = servers_res {
                for (name, val) in servers {
                    if !active.contains(&name) && !candidates.contains(&name) {
                        unsynced
                            .entry(name)
                            .or_insert_with(|| (Vec::new(), val))
                            .0
                            .push(source.to_owned());
                    }
                }
            }
        }
    }

    unsynced
        .into_iter()
        .map(|(name, (sources, val))| (name, sources, val))
        .collect()
}

pub fn import_unsynced_server(surface: &Path, name: &str, config: Value) -> Result<()> {
    let candidate_path = surface.join(DISABLE_MCP_FILE);
    let mut config_data = read_config_or_default(&candidate_path)?;
    config_data.mcp_servers.insert(name.to_owned(), config);
    write_config(&candidate_path, &config_data)?;
    Ok(())
}

pub fn inspect(surface: &Path) -> McpStatus {
    let mut status = McpStatus::default();

    match read_config(&surface.join(ACTIVE_MCP_FILE)) {
        Ok(config) => {
            status.active_servers = keys(&config.mcp_servers);
            collect_descriptions(&mut status, &config.mcp_servers);
        }
        Err(error) => status.issues.push(format!("{ACTIVE_MCP_FILE}: {error}")),
    }

    match read_config(&surface.join(DISABLE_MCP_FILE)) {
        Ok(config) => {
            status.candidate_servers = keys(&config.mcp_servers);
            collect_descriptions(&mut status, &config.mcp_servers);
        }
        Err(error) => {
            let path = surface.join(DISABLE_MCP_FILE);
            if path.exists() {
                status.issues.push(format!("{DISABLE_MCP_FILE}: {error}"));
            }
        }
    }

    status.unsynced_servers =
        detect_unsynced_servers(&status.active_servers, &status.candidate_servers);
    for (name, _, config) in &status.unsynced_servers {
        if let Some(description) = crate::descriptions::mcp_server_description(config) {
            status
                .server_descriptions
                .entry(name.clone())
                .or_insert(description);
        }
    }

    status
}

fn collect_descriptions(status: &mut McpStatus, servers: &BTreeMap<String, Value>) {
    for (name, config) in servers {
        if let Some(description) = crate::descriptions::mcp_server_description(config) {
            status
                .server_descriptions
                .entry(name.clone())
                .or_insert(description);
        }
    }
}

pub fn sync_client_configs(new_active_servers: &BTreeMap<String, Value>) -> Result<()> {
    let home = crate::paths::home_dir()?;

    // 1. Claude Code (~/.claude.json)
    let claude_path = home.join(".claude.json");
    let mut claude_json = if claude_path.exists() {
        let raw = std::fs::read_to_string(&claude_path)?;
        serde_json::from_str(&raw).unwrap_or_else(|_| json!({}))
    } else {
        json!({})
    };
    if let Value::Object(ref mut map) = claude_json {
        map.insert(
            "mcpServers".to_owned(),
            serde_json::to_value(new_active_servers)?,
        );
    }
    if let Some(parent) = claude_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(
        &claude_path,
        serde_json::to_string_pretty(&claude_json)? + "\n",
    )?;

    // 2. Gemini (~/.gemini/config/mcp_config.json)
    let gemini_path = home.join(".gemini").join("config").join("mcp_config.json");
    let mut gemini_json = if gemini_path.exists() {
        let raw = std::fs::read_to_string(&gemini_path)?;
        serde_json::from_str(&raw).unwrap_or_else(|_| json!({}))
    } else {
        json!({})
    };
    if let Value::Object(ref mut map) = gemini_json {
        map.insert(
            "mcpServers".to_owned(),
            serde_json::to_value(new_active_servers)?,
        );
    }
    if let Some(parent) = gemini_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(
        &gemini_path,
        serde_json::to_string_pretty(&gemini_json)? + "\n",
    )?;

    // 3. Codex (~/.codex/config.toml)
    let codex_path = home.join(".codex").join("config.toml");
    let mut codex_toml = if codex_path.exists() {
        let raw = std::fs::read_to_string(&codex_path)?;
        toml::from_str(&raw).unwrap_or_else(|_| toml::Value::Table(toml::map::Map::new()))
    } else {
        toml::Value::Table(toml::map::Map::new())
    };
    let toml_servers: toml::Value =
        serde_json::from_value(serde_json::to_value(new_active_servers)?)?;
    if let toml::Value::Table(ref mut table) = codex_toml {
        table.insert("mcp_servers".to_owned(), toml_servers);
    }
    if let Some(parent) = codex_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&codex_path, toml::to_string_pretty(&codex_toml)? + "\n")?;

    // 4. Pi Agent (~/.pi/agent/mcp.json)
    let pi_path = home.join(".pi").join("agent").join("mcp.json");
    let mut pi_json = if pi_path.exists() {
        let raw = std::fs::read_to_string(&pi_path)?;
        serde_json::from_str(&raw).unwrap_or_else(|_| json!({}))
    } else {
        json!({})
    };
    if let Value::Object(ref mut map) = pi_json {
        map.insert(
            "mcpServers".to_owned(),
            serde_json::to_value(new_active_servers)?,
        );
    }
    if let Some(parent) = pi_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(
        &pi_path,
        serde_json::to_string_pretty(&pi_json)? + "\n",
    )?;

    Ok(())
}

pub fn sync_missing_surface_mcp_servers(surface: &Path) -> Result<()> {
    let active_path = surface.join(ACTIVE_MCP_FILE);
    let active_config = read_config(&active_path)?;
    if active_config.mcp_servers.is_empty() {
        return Ok(());
    }

    let home = crate::paths::home_dir()?;
    sync_missing_json_client(&home.join(".claude.json"), &active_config.mcp_servers)?;
    sync_missing_json_client(
        &home.join(".gemini").join("config").join("mcp_config.json"),
        &active_config.mcp_servers,
    )?;
    sync_missing_codex_client(
        &home.join(".codex").join("config.toml"),
        &active_config.mcp_servers,
    )?;
    sync_missing_json_client(
        &home.join(".pi").join("agent").join("mcp.json"),
        &active_config.mcp_servers,
    )?;
    Ok(())
}

fn sync_missing_json_client(path: &Path, active_servers: &BTreeMap<String, Value>) -> Result<()> {
    let mut root = if path.exists() {
        let raw = std::fs::read_to_string(path)?;
        serde_json::from_str(&raw)?
    } else {
        json!({})
    };
    let root_map = root
        .as_object_mut()
        .ok_or_else(|| eyre!("MCP config root must be a JSON object: {}", path.display()))?;
    let servers = root_map
        .entry("mcpServers".to_owned())
        .or_insert_with(|| json!({}));
    let servers_map = servers
        .as_object_mut()
        .ok_or_else(|| eyre!("mcpServers must be a JSON object: {}", path.display()))?;

    let mut changed = false;
    for (name, config) in active_servers {
        if !servers_map.contains_key(name) {
            servers_map.insert(name.clone(), config.clone());
            changed = true;
        }
    }
    if changed {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, serde_json::to_string_pretty(&root)? + "\n")?;
    }
    Ok(())
}

fn sync_missing_codex_client(path: &Path, active_servers: &BTreeMap<String, Value>) -> Result<()> {
    let mut root = if path.exists() {
        let raw = std::fs::read_to_string(path)?;
        toml::from_str(&raw)?
    } else {
        toml::Value::Table(toml::map::Map::new())
    };
    let root_map = root
        .as_table_mut()
        .ok_or_else(|| eyre!("MCP config root must be a TOML table: {}", path.display()))?;
    let servers = root_map
        .entry("mcp_servers".to_owned())
        .or_insert_with(|| toml::Value::Table(toml::map::Map::new()));
    let servers_map = servers
        .as_table_mut()
        .ok_or_else(|| eyre!("mcp_servers must be a TOML table: {}", path.display()))?;

    let mut changed = false;
    for (name, config) in active_servers {
        if !servers_map.contains_key(name) {
            let server: toml::Value = serde_json::from_value(config.clone())?;
            servers_map.insert(name.clone(), server);
            changed = true;
        }
    }
    if changed {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, toml::to_string_pretty(&root)? + "\n")?;
    }
    Ok(())
}

fn read_config_or_default(path: &Path) -> Result<McpConfig> {
    if path.exists() {
        read_config(path)
    } else {
        Ok(McpConfig::default())
    }
}

pub(crate) fn read_config(path: &Path) -> Result<McpConfig> {
    let raw = std::fs::read_to_string(path)?;
    Ok(serde_json::from_str(&raw)?)
}

pub(crate) fn write_config(path: &Path, config: &McpConfig) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, serde_json::to_string_pretty(config)? + "\n")?;
    Ok(())
}

fn keys(map: &BTreeMap<String, Value>) -> Vec<String> {
    map.keys().cloned().collect()
}

pub fn disable_mcp_server(surface: &Path, name: &str) -> Result<()> {
    let active_path = surface.join(ACTIVE_MCP_FILE);
    let disable_path = surface.join(DISABLE_MCP_FILE);
    let mut active_data = read_config(&active_path)?;
    let mut disable_data = read_config_or_default(&disable_path)?;

    if let Some(config) = active_data.mcp_servers.remove(name) {
        disable_data.mcp_servers.insert(name.to_owned(), config);
    }

    write_config(&active_path, &active_data)?;
    write_config(&disable_path, &disable_data)?;
    sync_client_configs(&active_data.mcp_servers)?;
    Ok(())
}

pub fn enable_mcp_server(surface: &Path, name: &str) -> Result<()> {
    let active_path = surface.join(ACTIVE_MCP_FILE);
    let disable_path = surface.join(DISABLE_MCP_FILE);
    let mut active_data = read_config_or_default(&active_path)?;
    let mut disable_data = read_config(&disable_path)?;

    if let Some(config) = disable_data.mcp_servers.remove(name) {
        active_data.mcp_servers.insert(name.to_owned(), config);
    }

    write_config(&active_path, &active_data)?;
    write_config(&disable_path, &disable_data)?;
    sync_client_configs(&active_data.mcp_servers)?;
    Ok(())
}

pub fn delete_mcp_server(surface: &Path, name: &str, is_disabled: bool) -> Result<()> {
    let active_path = surface.join(ACTIVE_MCP_FILE);
    let disable_path = surface.join(DISABLE_MCP_FILE);

    if is_disabled {
        let mut disable_data = read_config(&disable_path)?;
        disable_data.mcp_servers.remove(name);
        write_config(&disable_path, &disable_data)?;
    } else {
        let mut active_data = read_config(&active_path)?;
        active_data.mcp_servers.remove(name);
        write_config(&active_path, &active_data)?;
        sync_client_configs(&active_data.mcp_servers)?;
    }
    Ok(())
}
