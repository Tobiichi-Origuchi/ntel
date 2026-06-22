use crate::config::AppConfig;
use anyhow::{Context, Result};
use console::style;
use indicatif::{ProgressBar, ProgressStyle};
use nte_patcher::model::{ResTask, TaskType};
use nte_patcher::parser::get_reslist;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use tokio::fs;

pub async fn run_doctor(config: &AppConfig) -> Result<()> {
    let regions = config.region.to_vec();

    for region in regions {
        println!(
            "\n{} {}",
            style("===").cyan(),
            style(format!("Checking integrity for {:?}", region))
                .bold()
                .cyan()
        );

        let region_dir = config.game_dir.join(region.dir_name());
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

        let mut expected_files: Vec<(PathBuf, u64)> = Vec::with_capacity(tasks.len());

        for task in tasks {
            match task.task_type {
                TaskType::Normal | TaskType::Block { .. } => {
                    expected_files.push((region_dir.join(&task.target_path), task.filesize));
                }
                TaskType::Pak { entries } => {
                    for entry in entries.iter() {
                        expected_files.push((region_dir.join(&entry.name), entry.size));
                    }
                }
            }
        }

        let total_files = expected_files.len();
        println!("Validating {} files...", total_files);

        let pb = Arc::new(ProgressBar::new(total_files as u64));
        pb.set_style(
            ProgressStyle::default_bar()
                .template("{spinner:.green} [{elapsed_precise}] [{wide_bar:.cyan/blue}] {pos}/{len} files")?
                .progress_chars("#>-"),
        );

        let missing = Arc::new(AtomicU64::new(0));
        let size_mismatch = Arc::new(AtomicU64::new(0));

        let semaphore = Arc::new(tokio::sync::Semaphore::new(config.concurrent_tasks));

        let mut tasks_set = tokio::task::JoinSet::new();
        for (path, expected_size) in expected_files {
            let pb = pb.clone();
            let missing = missing.clone();
            let size_mismatch = size_mismatch.clone();
            let semaphore = semaphore.clone();

            tasks_set.spawn(async move {
                let _permit = semaphore.acquire().await.unwrap();
                match fs::metadata(&path).await {
                    Ok(meta) if meta.len() == expected_size => {}
                    Ok(_) => {
                        size_mismatch.fetch_add(1, Ordering::Relaxed);
                    }
                    Err(_) => {
                        missing.fetch_add(1, Ordering::Relaxed);
                    }
                }
                pb.inc(1);
            });
        }

        while let Some(res) = tasks_set.join_next().await {
            if let Err(e) = res {
                eprintln!("  Note: file check task panicked: {}", e);
            }
        }

        pb.finish_and_clear();

        let missing = missing.load(Ordering::Relaxed);
        let size_mismatch = size_mismatch.load(Ordering::Relaxed);

        if missing == 0 && size_mismatch == 0 {
            println!("{} All files are intact and correct!", style("✔").green());
        } else {
            println!(
                "{} Found {} missing files and {} corrupted files (size mismatch).",
                style("⚠").yellow(),
                style(missing).red(),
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
