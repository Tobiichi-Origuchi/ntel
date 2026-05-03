use crate::cli::ServerRegion;
use crate::config::AppConfig;
use anyhow::{Context, Result};
use console::style;
use indicatif::{ProgressBar, ProgressStyle};
use nte_patcher::model::{ResTask, TaskType};
use nte_patcher::parser::get_reslist;
use std::path::PathBuf;
use tokio::fs;

pub async fn run_doctor(config: &AppConfig) -> Result<()> {
    let regions = match config.region {
        ServerRegion::Both => vec![ServerRegion::Global, ServerRegion::CN],
        _ => vec![config.region.clone()],
    };

    for region in regions {
        println!(
            "\n{} {}",
            style("===").cyan(),
            style(format!("Checking integrity for {:?}", region))
                .bold()
                .cyan()
        );

        let region_dir = config.game_dir.join(format!("{:?}", region).to_lowercase());
        let xml_path = region_dir.join("ResList.xml");

        if !xml_path.exists() {
            println!(
                "{} ResList.xml not found at {:?}. Please run `ntel update` first.",
                style("✗").red(),
                xml_path
            );
            continue;
        }

        let reslist = get_reslist(&xml_path).context("Failed to parse ResList.xml")?;
        let tasks = ResTask::from_reslist(reslist);

        let mut expected_files: Vec<(PathBuf, u64)> = Vec::new();

        for task in tasks {
            match task.task_type {
                TaskType::Normal | TaskType::Block { .. } => {
                    expected_files.push((region_dir.join(&task.target_path), task.filesize));
                }
                TaskType::Pak { entries } => {
                    for entry in entries {
                        expected_files.push((region_dir.join(&entry.name), entry.size));
                    }
                }
            }
        }

        let total_files = expected_files.len();
        println!("Validating {} files...", total_files);

        let pb = ProgressBar::new(total_files as u64);
        pb.set_style(
            ProgressStyle::default_bar()
                .template("{spinner:.green} [{elapsed_precise}] [{wide_bar:.cyan/blue}] {pos}/{len} files")?
                .progress_chars("#>-"),
        );

        let mut missing_files = 0;
        let mut size_mismatch = 0;

        for (path, expected_size) in expected_files {
            if !path.exists() {
                missing_files += 1;
            } else if let Ok(meta) = fs::metadata(&path).await {
                if meta.len() != expected_size {
                    size_mismatch += 1;
                }
            } else {
                missing_files += 1; // Cannot read metadata
            }
            pb.inc(1);
        }

        pb.finish_and_clear();

        if missing_files == 0 && size_mismatch == 0 {
            println!("{} All files are intact and correct!", style("✔").green());
        } else {
            println!(
                "{} Found {} missing files and {} corrupted files (size mismatch).",
                style("⚠").yellow(),
                style(missing_files).red(),
                style(size_mismatch).red()
            );
            println!(
                "  {}",
                style("Hint: Run `ntel update` to automatically repair your installation.").dim()
            );
        }
    }

    Ok(())
}
