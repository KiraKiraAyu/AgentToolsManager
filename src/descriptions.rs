use std::path::Path;

use serde_json::Value;

/// Extract the `description:` value from the YAML frontmatter of a markdown
/// file. This is a deliberate line-based parse (not full YAML) so it stays
/// cheap enough to run for every entry during a surface inspection.
#[must_use]
pub fn frontmatter_description(path: &Path) -> Option<String> {
    let raw = std::fs::read_to_string(path).ok()?;
    parse_frontmatter_description(&raw)
}

fn parse_frontmatter_description(raw: &str) -> Option<String> {
    let mut lines = raw.lines();
    if lines.next()?.trim_end() != "---" {
        return None;
    }
    for line in lines {
        let line = line.trim_end();
        if line == "---" || line == "..." {
            return None;
        }
        let trimmed = line.trim_start();
        if let Some(rest) = trimmed.strip_prefix("description:") {
            let value = rest.trim();
            if value.is_empty() {
                return None;
            }
            let unquoted = strip_quotes(value);
            return if unquoted.is_empty() {
                None
            } else {
                Some(unquoted.to_owned())
            };
        }
    }
    None
}

fn strip_quotes(value: &str) -> &str {
    if let Some(inner) = value.strip_prefix('"').and_then(|v| v.strip_suffix('"')) {
        return inner;
    }
    if let Some(inner) = value.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')) {
        return inner;
    }
    value
}

/// Look up the description for a single entry of a surface directory.
///
/// - `skills/<entry>/SKILL.md` frontmatter (lowercase `skill.md` as fallback)
/// - `agents/<entry>` frontmatter (the entry is the markdown file itself)
/// - everything else has no description source
#[must_use]
pub fn entry_description(root: &Path, dir_name: &str, entry: &str) -> Option<String> {
    match dir_name {
        "skills" => {
            let dir = root.join(dir_name).join(entry);
            frontmatter_description(&dir.join("SKILL.md"))
                .or_else(|| frontmatter_description(&dir.join("skill.md")))
        }
        "agents" => frontmatter_description(&root.join(dir_name).join(entry)),
        _ => None,
    }
}

/// Summarize an MCP server config: prefer an explicit `description` field,
/// fall back to the launch command with args, then to a remote URL.
#[must_use]
pub fn mcp_server_description(config: &Value) -> Option<String> {
    if let Some(description) = config.get("description").and_then(Value::as_str) {
        let trimmed = description.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_owned());
        }
    }
    if let Some(command) = config.get("command").and_then(Value::as_str) {
        let mut summary = command.to_owned();
        if let Some(args) = config.get("args").and_then(Value::as_array) {
            for arg in args.iter().filter_map(Value::as_str) {
                summary.push(' ');
                summary.push_str(arg);
            }
        }
        return Some(summary);
    }
    config.get("url").and_then(Value::as_str).map(str::to_owned)
}
