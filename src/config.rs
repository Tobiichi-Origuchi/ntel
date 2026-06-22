use crate::cli::ServerRegion;
use anyhow::{Context, Result};
use dialoguer::{Input, Select, theme::ColorfulTheme};
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Normalize a path: resolve `~`, `.` and `..` components, and make it absolute.
pub fn expand_path(path: &str) -> PathBuf {
    let path_str = path.trim();
    let mut path_buf = if path_str.starts_with("~/") {
        dirs::home_dir()
            .map(|mut home| {
                if let Some(rest) = path_str.strip_prefix("~/") {
                    home.push(rest);
                }
                home
            })
            .unwrap_or_else(|| PathBuf::from(path_str))
    } else if path_str == "~" {
        dirs::home_dir().unwrap_or_else(|| PathBuf::from(path_str))
    } else {
        PathBuf::from(path_str)
    };

    if !path_buf.is_absolute()
        && let Ok(cwd) = std::env::current_dir()
    {
        path_buf = cwd.join(path_buf);
    }

    normalize_components(path_buf)
}

/// Normalize `.` and `..` components in a path (pure path manipulation, no I/O).
pub fn normalize_path(path: impl AsRef<Path>) -> PathBuf {
    let path = path.as_ref();
    let buf = if path.is_absolute() {
        path.to_path_buf()
    } else if let Ok(cwd) = std::env::current_dir() {
        cwd.join(path)
    } else {
        path.to_path_buf()
    };
    normalize_components(buf)
}

fn normalize_components(buf: PathBuf) -> PathBuf {
    let mut clean = PathBuf::new();
    for component in buf.components() {
        match component {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                clean.pop();
            }
            _ => clean.push(component),
        }
    }
    clean
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct AppConfig {
    pub region: ServerRegion,
    pub game_dir: PathBuf,
    pub bucket_dir: PathBuf,
    pub concurrent_tasks: usize,
}

impl AppConfig {
    pub fn config_path() -> Result<PathBuf> {
        ProjectDirs::from("com", "NTEGame", "ntel")
            .map(|proj_dirs| proj_dirs.config_dir().join("config.toml"))
            .with_context(|| "Config directory not found")
    }

    pub fn load_or_wizard() -> Result<Self> {
        let path = Self::config_path()?;
        if path.exists() {
            let content = std::fs::read_to_string(&path)
                .with_context(|| format!("Failed to read config file at {:?}", path))?;
            let mut config: AppConfig =
                toml::from_str(&content).with_context(|| "Failed to parse config.toml")?;

            config.game_dir = normalize_path(&config.game_dir);
            config.bucket_dir = normalize_path(&config.bucket_dir);

            Ok(config)
        } else {
            println!("No configuration found. Running first-time setup...");
            let config = Self::run_wizard()?;
            config.save()?;
            Ok(config)
        }
    }

    pub fn save(&self) -> Result<()> {
        let path = Self::config_path()?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("Failed to create config directory at {:?}", parent))?;
        }
        let content = toml::to_string_pretty(self)?;
        std::fs::write(&path, content)
            .with_context(|| format!("Failed to write config file at {:?}", path))?;
        println!("Configuration saved to {:?}", path);
        Ok(())
    }

    pub fn run_wizard() -> Result<Self> {
        let theme = ColorfulTheme::default();

        let region_selections = &["Global (国际服)", "CN (国服)", "Both (双服)"];
        let selection = Select::with_theme(&theme)
            .with_prompt("Select target server region")
            .default(0)
            .items(&region_selections[..])
            .interact()?;

        let region = match selection {
            0 => ServerRegion::Global,
            1 => ServerRegion::CN,
            _ => ServerRegion::Both,
        };

        let game_dir_str: String = Input::with_theme(&theme)
            .with_prompt("Enter the game installation directory")
            .interact_text()?;

        let game_dir = expand_path(&game_dir_str);
        let default_bucket = game_dir.join(".nte_bucket");

        let bucket_dir_str: String = Input::with_theme(&theme)
            .with_prompt("Enter the cache bucket directory")
            .default(default_bucket.to_string_lossy().into_owned())
            .interact_text()?;

        let bucket_dir = expand_path(&bucket_dir_str);

        let concurrent: usize = Input::with_theme(&theme)
            .with_prompt("Enter maximum concurrent tasks")
            .default(8)
            .interact_text()?;

        Ok(AppConfig {
            region,
            game_dir,
            bucket_dir,
            concurrent_tasks: concurrent,
        })
    }
}
