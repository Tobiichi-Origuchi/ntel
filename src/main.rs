pub mod cli;
pub mod config;
pub mod constants;
pub mod doctor;
pub mod download;
pub mod gc;
pub mod metadata;
pub mod network;

use anyhow::Result;
use clap::Parser;
use cli::{Cli, Commands, ServerRegion};
use config::AppConfig;
use console::style;
use std::sync::Arc;
use std::time::Duration;

/// Process a single region: sort CDNs → fetch metadata → download files.
async fn update_region(
    region: &ServerRegion,
    config: &AppConfig,
    client: &reqwest::Client,
) -> Result<()> {
    let cdns = network::sort_cdns_by_latency(region.constants().base_urls, client).await?;

    let xml_path = metadata::process_metadata(region, &config.game_dir, &cdns[0], client).await?;

    println!("{} Metadata pipeline finished.", style("✔").green());

    download::download_tasks(region, &xml_path, config, &cdns).await?;

    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();

    if let Some(Commands::Config) = cli.command {
        println!("{}", style("Resetting configuration...").bold().cyan());
        let config = AppConfig::run_wizard()?;
        config.save()?;
        return Ok(());
    }

    let mut config = AppConfig::load_or_wizard()?;

    if let Some(region) = cli.region {
        config.region = region;
    }
    if let Some(game_dir) = cli.game_dir {
        config.game_dir = config::expand_path(&game_dir.to_string_lossy());
    }
    if let Some(bucket_dir) = cli.bucket_dir {
        config.bucket_dir = config::expand_path(&bucket_dir.to_string_lossy());
    }
    if let Some(concurrent) = cli.concurrent {
        config.concurrent_tasks = concurrent;
    }

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .tcp_keepalive(Duration::from_secs(60))
        .build()?;

    let cmd = cli.command.unwrap_or(Commands::Update);
    match cmd {
        Commands::Update => {
            println!(
                "\n{} {}",
                style("==>").green().bold(),
                style("Starting update process...").bold()
            );

            let regions = config.region.to_vec();
            let config = Arc::new(config);

            if regions.len() > 1 {
                let handles: Vec<_> = regions
                    .iter()
                    .map(|region| {
                        let config = Arc::clone(&config);
                        let client = client.clone();
                        let region = region.clone();
                        tokio::spawn(async move {
                            println!(
                                "\n{} {}",
                                style("===").cyan(),
                                style(format!("Processing {:?}", region))
                                    .cyan()
                                    .bold()
                            );
                            update_region(&region, &config, &client).await
                        })
                    })
                    .collect();

                for handle in handles {
                    handle.await??;
                }
            } else {
                println!(
                    "\n{} {}",
                    style("===").cyan(),
                    style(format!("Processing {:?}", regions[0]))
                        .cyan()
                        .bold()
                );
                update_region(&regions[0], &config, &client).await?;
            }

            println!(
                "\n{} {}",
                style("🎉").bold(),
                style("Update completed! Your game is ready to play.")
                    .green()
                    .bold()
            );

            println!(
                "\n{} Triggering automatic Garbage Collection...",
                style("ℹ").blue()
            );
            if let Err(e) = gc::run_gc(&config).await {
                println!(
                    "{} Auto-GC encountered an error: {}",
                    style("⚠").yellow(),
                    e
                );
            }
        }
        Commands::Gc => {
            println!(
                "\n{} {}",
                style("==>").green().bold(),
                style("Running Manual Garbage Collection...").bold()
            );
            gc::run_gc(&config).await?;
        }
        Commands::Doctor => {
            println!(
                "\n{} {}",
                style("==>").green().bold(),
                style("Checking game files integrity...").bold()
            );
            doctor::run_doctor(&config).await?;
        }
        Commands::Config => unreachable!(),
    }

    Ok(())
}
