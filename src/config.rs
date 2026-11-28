use crate::BoxError;
use serde::Deserialize;
use serde_json::Value;
use std::{fs, path::PathBuf};

/// Built-in defaults. A user file overrides any subset of them.
const DEFAULTS: &str = include_str!("../config.json");

#[derive(Debug, Clone, Deserialize)]
pub struct Config {
    pub refresh_seconds: u64,
    pub window: WindowMode,
    pub warn_percent: f64,
    pub critical_percent: f64,
    pub colours: Colours,
    pub claude: ClaudeConfig,
    pub codex: CodexConfig,
}

/// Which usage window a circle shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WindowMode {
    /// The most constrained window.
    Max,
    Session,
    Weekly,
}

#[derive(Debug, Clone, Copy, Deserialize)]
pub struct Colours {
    pub normal: Rgb,
    pub warn: Rgb,
    pub critical: Rgb,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub struct Rgb(pub [u8; 3]);

impl TryFrom<String> for Rgb {
    type Error = String;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        let hex = value.strip_prefix('#').unwrap_or(&value);
        let byte = |ix: usize| {
            hex.get(ix..ix + 2)
                .and_then(|it| u8::from_str_radix(it, 16).ok())
        };
        match (hex.len(), byte(0), byte(2), byte(4)) {
            (6, Some(r), Some(g), Some(b)) => Ok(Self([r, g, b])),
            _ => Err(format!("{value:?} is not a #rrggbb colour")),
        }
    }
}

#[test]
fn colours_parse_from_hex() {
    assert_eq!(Rgb::try_from("#ff9500".to_owned()), Ok(Rgb([255, 149, 0])));
    assert_eq!(Rgb::try_from("6c8ea8".to_owned()), Ok(Rgb([108, 142, 168])));
    assert!(Rgb::try_from("#ff95".to_owned()).is_err());
    assert!(Rgb::try_from("#gg0000".to_owned()).is_err());
}

#[derive(Debug, Clone, Deserialize)]
pub struct ClaudeConfig {
    pub enabled: bool,
    pub usage_url: String,
    pub beta_header: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CodexConfig {
    pub enabled: bool,
    pub max_session_files: usize,
}

pub fn home() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .expect("HOME MUST be set")
}

fn user_path() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home().join(".config"))
        .join("token-monitor/config.json")
}

pub fn load() -> Result<Config, BoxError> {
    let mut config = serde_json::from_str(DEFAULTS)?;
    if let Ok(text) = fs::read_to_string(user_path()) {
        merge(&mut config, serde_json::from_str(&text)?);
    }
    Ok(serde_json::from_value(config)?)
}

fn merge(base: &mut Value, over: Value) {
    match (base, over) {
        (Value::Object(base), Value::Object(over)) => {
            for (key, value) in over {
                merge(base.entry(key).or_insert(Value::Null), value);
            }
        }
        (base, over) => *base = over,
    }
}

#[test]
fn user_settings_override_only_what_they_name() {
    let mut config = serde_json::from_str(DEFAULTS).unwrap();
    merge(
        &mut config,
        serde_json::json!({ "window": "session", "codex": { "enabled": false } }),
    );
    let config: Config = serde_json::from_value(config).unwrap();
    assert_eq!(config.window, WindowMode::Session);
    assert!(!config.codex.enabled);
    assert_eq!(config.codex.max_session_files, 20);
    assert!(config.claude.enabled);
}
