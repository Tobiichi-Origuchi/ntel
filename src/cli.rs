use clap::{Parser, Subcommand, ValueEnum};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize, ValueEnum, PartialEq)]
pub enum ServerRegion {
    #[serde(rename = "global")]
    Global,
    #[serde(rename = "cn")]
    CN,
    #[serde(rename = "both")]
    Both,
}

#[derive(Parser, Debug)]
#[command(
    name = "ntel",
    version,
    about = "Neverness to Everness (NTE) CLI Patcher"
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Commands>,

    /// Override the server region (Global, CN, Both)
    #[arg(short, long, value_enum)]
    pub region: Option<ServerRegion>,

    /// Override the game directory
    #[arg(short, long)]
    pub game_dir: Option<PathBuf>,

    /// Override the bucket directory (cache)
    #[arg(short, long)]
    pub bucket_dir: Option<PathBuf>,

    /// Override maximum concurrent tasks
    #[arg(short, long)]
    pub concurrent: Option<usize>,
}

#[derive(Subcommand, Debug)]
pub enum Commands {
    /// Update the game (default)
    Update,
    /// Reset configuration
    Config,
    /// Run garbage collection to free disk space
    Gc,
    /// Check game files integrity
    Doctor,
}
