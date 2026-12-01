use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    #[serde(default)]
    pub defaults: Defaults,
    #[serde(default)]
    pub commands: BTreeMap<String, CommandDef>,
    #[serde(default)]
    pub groups: BTreeMap<String, Vec<String>>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Defaults {
    pub timeout: Option<u64>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommandDef {
    #[serde(default)]
    pub run: Vec<Vec<String>>,
    #[serde(default)]
    pub needs: Vec<String>,
    #[serde(default)]
    pub params: Vec<String>,
    pub host: Option<String>,
    pub cwd: Option<String>,
    pub timeout: Option<u64>,
    pub lock: Option<String>,
}

pub fn load(path: &Path) -> Result<Config, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
}

/// Expand the requested IDs and their needs into execution order.
pub fn resolve(config: &Config, names: &[String]) -> Result<Vec<String>, String> {
    let mut order = Vec::new();
    for name in names {
        add(config, name, &mut order, &mut Vec::new())?;
    }
    Ok(order)
}

fn add(
    config: &Config,
    name: &str,
    order: &mut Vec<String>,
    stack: &mut Vec<String>,
) -> Result<(), String> {
    if order.iter().any(|id| id == name) {
        return Ok(());
    }
    if stack.iter().any(|id| id == name) {
        return Err(format!("cycle in needs or groups: {name}"));
    }
    if let Some(members) = config.groups.get(name) {
        stack.push(name.to_string());
        for member in members {
            add(config, member, order, stack)?;
        }
        stack.pop();
        return Ok(());
    }
    let Some(command) = config.commands.get(name) else {
        return Err(format!("unknown command or group: {name}"));
    };
    stack.push(name.to_string());
    for need in &command.needs {
        add(config, need, order, stack)?;
    }
    stack.pop();
    if !order.iter().any(|id| id == name) {
        order.push(name.to_string());
    }
    Ok(())
}

pub fn validate_params(
    config: &Config,
    order: &[String],
    params: &BTreeMap<String, String>,
) -> Result<(), String> {
    for name in params.keys() {
        let declared = order
            .iter()
            .any(|id| config.commands[id].params.contains(name));
        if !declared {
            return Err(format!("unknown param: {name}"));
        }
    }
    for id in order {
        for param in &config.commands[id].params {
            if param == crate::verify::OPTIONAL_PARAM {
                continue;
            }
            if !params.contains_key(param) {
                return Err(format!("{id}: --param {param}=<value> is required"));
            }
        }
    }
    if let Some(value) = params.get(crate::verify::OPTIONAL_PARAM)
        && !value.is_empty()
    {
        crate::verify::parse_pixels(value)?;
    }
    Ok(())
}

pub fn validate(config: &Config, order: &[String]) -> Result<(), String> {
    for id in order {
        let command = &config.commands[id];
        if command.run.is_empty() {
            return Err(format!("{id}: run is empty"));
        }
        if let Some(host) = &command.host
            && host != "windows"
            && host != "wsl"
        {
            return Err(format!("{id}: unknown host: {host}"));
        }
        if command.run.iter().any(|step| step.is_empty()) {
            return Err(format!("{id}: an empty command in run"));
        }
        if let Some(lock) = &command.lock
            && !lock.chars().all(|character| {
                character.is_ascii_alphanumeric() || character == '_' || character == '-'
            })
        {
            return Err(format!("{id}: invalid lock name: {lock}"));
        }
    }
    Ok(())
}
