use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

use super::model::RuleSet;

pub fn rulesets_dir() -> Result<PathBuf> {
    let base = dirs::data_dir().context("no user data directory")?;
    let dir = base.join("pdf-ranger").join("rulesets");
    fs::create_dir_all(&dir).with_context(|| format!("create {}", dir.display()))?;
    Ok(dir)
}

pub fn ruleset_path(name: &str) -> Result<PathBuf> {
    let safe: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if safe.is_empty() {
        bail!("invalid ruleset name");
    }
    Ok(rulesets_dir()?.join(format!("{safe}.json")))
}

pub fn save_ruleset(set: &RuleSet) -> Result<PathBuf> {
    let path = ruleset_path(&set.name)?;
    let json = serde_json::to_string_pretty(set).context("serialize ruleset")?;
    fs::write(&path, json).with_context(|| format!("write {}", path.display()))?;
    Ok(path)
}

pub fn load_ruleset(name: &str) -> Result<RuleSet> {
    let path = ruleset_path(name)?;
    load_ruleset_file(&path)
}

pub fn load_ruleset_file(path: &Path) -> Result<RuleSet> {
    let data = fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
    serde_json::from_str(&data).context("parse ruleset JSON")
}

pub fn list_rulesets() -> Result<Vec<String>> {
    let dir = rulesets_dir()?;
    let mut names = Vec::new();
    for entry in fs::read_dir(&dir).with_context(|| format!("read {}", dir.display()))? {
        let entry = entry?;
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        if let Ok(set) = load_ruleset_file(&path) {
            names.push(set.name);
        } else if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
            names.push(stem.to_string());
        }
    }
    names.sort();
    names.dedup();
    Ok(names)
}

pub fn delete_ruleset(name: &str) -> Result<()> {
    let path = ruleset_path(name)?;
    if path.exists() {
        fs::remove_file(&path).with_context(|| format!("delete {}", path.display()))?;
    }
    Ok(())
}
