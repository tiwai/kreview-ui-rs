use crate::models::Severity;
use crate::usercmd::{validate_key, UserCommand};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

/// How commit IDs in the review database are to be interpreted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, clap::ValueEnum)]
pub enum DbMode {
    /// Legacy: directory/`sha` is the commit ID of the expanded tree.
    #[default]
    Tree,
    /// New: directory/`sha` is the kernel-source.git commit ID, and
    /// `tree-commit` holds the expanded tree commit ID.
    Ksource,
}

impl std::str::FromStr for DbMode {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_ascii_lowercase().as_str() {
            "tree" => Ok(DbMode::Tree),
            "ksource" => Ok(DbMode::Ksource),
            _ => Err(format!("Invalid db_mode '{}' (expected tree or ksource)", s)),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Config {
    pub db_mode: DbMode,
    pub database_path: PathBuf,
    pub default_branch: String,
    pub downstream_repo: Option<PathBuf>,
    pub suse_repo: Option<PathBuf>,
    pub upstream_repo: Option<PathBuf>,
    pub theme: String,
    pub show_token_stats: bool,
    pub markers_dir: PathBuf,
    pub notes_dir: PathBuf,
    pub models: Option<Vec<String>>,
    pub severity: Option<Severity>,
    pub author: Option<String>,
    pub subject: Option<String>,
    pub open_only: bool,
    pub no_cache: bool,
    pub commands: Vec<UserCommand>,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct ConfigJson {
    pub db_mode: Option<String>,
    pub database_path: Option<String>,
    pub default_branch: Option<String>,
    pub downstream_repo: Option<String>,
    pub suse_repo: Option<String>,
    pub upstream_repo: Option<String>,
    pub theme: Option<String>,
    pub show_token_stats: Option<bool>,
    pub markers_dir: Option<String>,
    pub notes_dir: Option<String>,
    pub models: Option<Vec<String>>,
    pub severity: Option<String>,
    pub author: Option<String>,
    pub subject: Option<String>,
    pub open_only: Option<bool>,
    pub no_cache: Option<bool>,
    pub commands: Option<Vec<UserCommand>>,
}

impl Default for Config {
    fn default() -> Self {
        let home_opt = std::env::var("HOME").ok();
        let markers_dir = if let Some(home) = home_opt.as_ref() {
            PathBuf::from(home).join(".local/share/kreview-ui/markers")
        } else {
            PathBuf::from(".local/share/kreview-ui/markers")
        };
        let notes_dir = if let Some(home) = home_opt.as_ref() {
            PathBuf::from(home).join(".local/kreview-ui/notes")
        } else {
            PathBuf::from(".local/kreview-ui/notes")
        };
        Config {
            db_mode: DbMode::default(),
            database_path: PathBuf::from("./kreviews"),
            default_branch: "SLE12-SP3-TD".to_string(),
            downstream_repo: None,
            suse_repo: None,
            upstream_repo: None,
            theme: "textual-dark".to_string(),
            show_token_stats: true,
            markers_dir,
            notes_dir,
            models: None,
            severity: None,
            author: None,
            subject: None,
            open_only: false,
            no_cache: false,
            commands: Vec::new(),
        }
    }
}

pub fn expand_tilde(path_str: &str) -> PathBuf {
    if path_str.starts_with("~/") || path_str == "~" {
        if let Ok(home) = std::env::var("HOME") {
            let mut buf = PathBuf::from(home);
            if path_str.len() > 2 {
                buf.push(&path_str[2..]);
            }
            return buf;
        }
    }
    PathBuf::from(path_str)
}

impl Config {
    pub fn load(custom_config_path: Option<&Path>) -> Self {
        let mut config = Config::default();

        // System config /etc/kreview-ui.json
        let system_config = Path::new("/etc/kreview-ui.json");
        if system_config.exists() {
            if let Ok(content) = fs::read_to_string(system_config) {
                if let Ok(json) = serde_json::from_str::<ConfigJson>(&content) {
                    config.apply_json(json);
                }
            }
        }

        // User config ~/.config/kreview-ui.json
        if let Ok(home) = std::env::var("HOME") {
            let user_config = PathBuf::from(home).join(".config/kreview-ui.json");
            if user_config.exists() {
                if let Ok(content) = fs::read_to_string(user_config) {
                    if let Ok(json) = serde_json::from_str::<ConfigJson>(&content) {
                        config.apply_json(json);
                    }
                }
            }
        }

        // Custom config file if explicitly provided
        if let Some(custom_path) = custom_config_path {
            if custom_path.exists() {
                if let Ok(content) = fs::read_to_string(custom_path) {
                    if let Ok(json) = serde_json::from_str::<ConfigJson>(&content) {
                        config.apply_json(json);
                    }
                }
            } else {
                eprintln!("Warning: Config file not found at {:?}", custom_path);
            }
        }

        config
    }

    pub fn apply_json(&mut self, json: ConfigJson) {
        if let Some(mode) = json.db_mode {
            match mode.parse::<DbMode>() {
                Ok(m) => self.db_mode = m,
                Err(err) => eprintln!("Warning: {}", err),
            }
        }
        if let Some(db_path) = json.database_path {
            self.database_path = expand_tilde(&db_path);
        }
        if let Some(branch) = json.default_branch {
            self.default_branch = branch;
        }
        if let Some(downstream) = json.downstream_repo {
            self.downstream_repo = Some(expand_tilde(&downstream));
        }
        if let Some(suse) = json.suse_repo {
            self.suse_repo = Some(expand_tilde(&suse));
        }
        if let Some(upstream) = json.upstream_repo {
            self.upstream_repo = Some(expand_tilde(&upstream));
        }
        if let Some(theme) = json.theme {
            self.theme = theme;
        }
        if let Some(show_stats) = json.show_token_stats {
            self.show_token_stats = show_stats;
        }
        if let Some(markers) = json.markers_dir {
            self.markers_dir = expand_tilde(&markers);
        }
        if let Some(notes) = json.notes_dir {
            self.notes_dir = expand_tilde(&notes);
        }
        if let Some(models) = json.models {
            self.models = Some(models);
        }
        if let Some(severity) = json.severity {
            if severity.is_empty()
                || severity.eq_ignore_ascii_case("off")
                || severity.eq_ignore_ascii_case("all")
            {
                self.severity = None;
            } else {
                match severity.parse::<Severity>() {
                    Ok(sev) => self.severity = Some(sev),
                    Err(err) => eprintln!("Warning: {}", err),
                }
            }
        }
        if let Some(author) = json.author {
            if author.is_empty() {
                self.author = None;
            } else {
                self.author = Some(author);
            }
        }
        if let Some(subject) = json.subject {
            if subject.is_empty() {
                self.subject = None;
            } else {
                self.subject = Some(subject);
            }
        }
        if let Some(open_only) = json.open_only {
            self.open_only = open_only;
        }
        if let Some(no_cache) = json.no_cache {
            self.no_cache = no_cache;
        }
        if let Some(commands) = json.commands {
            self.commands = commands
                .into_iter()
                .filter(|c| match validate_key(&c.key) {
                    Ok(_) => true,
                    Err(err) => {
                        eprintln!("Warning: ignoring command {:?}: {}", c.label(), err);
                        false
                    }
                })
                .collect();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_expand_tilde() {
        std::env::set_var("HOME", "/custom/home");
        assert_eq!(
            expand_tilde("~/test/path"),
            PathBuf::from("/custom/home/test/path")
        );
        assert_eq!(expand_tilde("~"), PathBuf::from("/custom/home"));
        assert_eq!(
            expand_tilde("/regular/path"),
            PathBuf::from("/regular/path")
        );
    }

    #[test]
    fn test_config_open_only() {
        let mut config = Config::default();
        assert!(!config.open_only);
        let json: ConfigJson = serde_json::from_str(r#"{"open_only": true}"#).unwrap();
        config.apply_json(json);
        assert!(config.open_only);
        let json: ConfigJson = serde_json::from_str(r#"{"open_only": false}"#).unwrap();
        config.apply_json(json);
        assert!(!config.open_only);
    }

    #[test]
    fn test_config_json_apply() {
        let mut config = Config::default();
        let json = ConfigJson {
            default_branch: Some("TEST_BRANCH".to_string()),
            show_token_stats: Some(false),
            theme: Some("light".to_string()),
            ..Default::default()
        };
        config.apply_json(json);
        assert_eq!(config.default_branch, "TEST_BRANCH");
        assert_eq!(config.show_token_stats, false);
        assert_eq!(config.theme, "light");
    }

    #[test]
    fn test_config_notes_dir() {
        let mut config = Config::default();
        let json = ConfigJson {
            notes_dir: Some("/some/custom/notes".to_string()),
            ..Default::default()
        };
        config.apply_json(json);
        assert_eq!(config.notes_dir, PathBuf::from("/some/custom/notes"));
    }

    #[test]
    fn test_config_db_mode() {
        let mut config = Config::default();
        assert_eq!(config.db_mode, DbMode::Tree);
        let json: ConfigJson = serde_json::from_str(r#"{"db_mode": "ksource"}"#).unwrap();
        config.apply_json(json);
        assert_eq!(config.db_mode, DbMode::Ksource);
    }

    #[test]
    fn test_config_load() {
        // Test loading with None (no crash, default/global config)
        let config = Config::load(None);
        assert_eq!(config.default_branch, "SLE12-SP3-TD");

        // Test loading with a non-existent custom path (no crash)
        let config_missing = Config::load(Some(Path::new("nonexistent-file.json")));
        assert_eq!(config_missing.default_branch, "SLE12-SP3-TD");

        // Test loading with an explicit file
        let temp_dir = std::env::temp_dir();
        let config_file_path = temp_dir.join("kreview-ui-test-config.json");
        let content = r#"{
            "default_branch": "TEST_LOAD_BRANCH",
            "theme": "ansi-light",
            "severity": "medium",
            "author": "Alice",
            "subject": "fix"
        }"#;
        std::fs::write(&config_file_path, content).unwrap();

        let config_loaded = Config::load(Some(&config_file_path));
        assert_eq!(config_loaded.default_branch, "TEST_LOAD_BRANCH");
        assert_eq!(config_loaded.theme, "ansi-light");
        assert_eq!(config_loaded.severity, Some(Severity::Medium));
        assert_eq!(config_loaded.author, Some("Alice".to_string()));
        assert_eq!(config_loaded.subject, Some("fix".to_string()));

        // Clean up
        let _ = std::fs::remove_file(config_file_path);
    }

    #[test]
    fn test_config_filters_apply() {
        let mut config = Config::default();
        let json = ConfigJson {
            severity: Some("high".to_string()),
            author: Some("Bob".to_string()),
            subject: Some("net:".to_string()),
            ..Default::default()
        };
        config.apply_json(json);
        assert_eq!(config.severity, Some(Severity::High));
        assert_eq!(config.author, Some("Bob".to_string()));
        assert_eq!(config.subject, Some("net:".to_string()));

        // Test clearing filters with empty string or "off"
        let json_clear = ConfigJson {
            severity: Some("off".to_string()),
            author: Some("".to_string()),
            subject: Some("".to_string()),
            ..Default::default()
        };
        config.apply_json(json_clear);
        assert_eq!(config.severity, None);
        assert_eq!(config.author, None);
        assert_eq!(config.subject, None);
    }
}
