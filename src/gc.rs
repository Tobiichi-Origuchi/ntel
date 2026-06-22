use crate::config::AppConfig;
use anyhow::{Context, Result};
use nte_patcher::model::{ResTask, TaskType};
use nte_patcher::parser::get_reslist;
use std::collections::HashSet;
use std::path::PathBuf;
use tokio::fs;

pub fn build_whitelist(xml_paths: &[PathBuf]) -> Result<HashSet<String>> {
    let mut live_set = HashSet::new();

    for path in xml_paths {
        if !path.exists() {
            continue;
        }
        let reslist = get_reslist(path).context("Failed to parse ResList.xml")?;
        let tasks = ResTask::from_reslist(reslist);

        live_set.reserve(tasks.len());

        for task in tasks {
            match task.task_type {
                TaskType::Normal => {
                    live_set.insert(format!("{}.{}", task.md5, task.filesize));
                }
                TaskType::Block { ref blocks } => {
                    for block in blocks.iter() {
                        live_set.insert(format!("{}.{}", block.md5, block.size));
                    }
                }
                TaskType::Pak { .. } => {
                    live_set.insert(format!("{}.{}", task.md5, task.filesize));
                }
            }
        }
    }

    Ok(live_set)
}

pub async fn run_gc(config: &AppConfig) -> Result<()> {
    if !config.bucket_dir.exists() {
        return Ok(());
    }

    let regions = config.region.to_vec();

    let mut xml_paths = Vec::new();
    for region in regions {
        let region_dir = config.game_dir.join(region.dir_name());
        xml_paths.push(region_dir.join("ResList.xml"));
    }

    let live_set = build_whitelist(&xml_paths)?;

    let mut deleted_files = 0;
    let mut deleted_bytes = 0;

    let mut bucket_entries = fs::read_dir(&config.bucket_dir).await?;
    while let Some(shard_entry) = bucket_entries.next_entry().await? {
        let shard_path = shard_entry.path();
        if shard_path.is_dir() {
            let mut files = fs::read_dir(&shard_path).await?;
            while let Some(file_entry) = files.next_entry().await? {
                let file_path = file_entry.path();
                if file_path.is_file() {
                    let file_name = file_entry.file_name().to_string_lossy().to_string();

                    let should_delete =
                        file_name.starts_with("tmp.") || !live_set.contains(&file_name);

                    if should_delete {
                        if let Ok(meta) = fs::metadata(&file_path).await {
                            deleted_bytes += meta.len();
                        }
                        if fs::remove_file(&file_path).await.is_ok() {
                            deleted_files += 1;
                        }
                    }
                }
            }

            // Clean up empty shard dirs; only log unexpected failures
            if let Err(e) = fs::remove_dir(&shard_path).await
                && e.kind() != std::io::ErrorKind::DirectoryNotEmpty
                && e.kind() != std::io::ErrorKind::NotFound
            {
                eprintln!(
                    "  Note: Could not remove shard directory {}: {}",
                    shard_path.display(),
                    e
                );
            }
        }
    }

    use console::style;
    use indicatif::HumanBytes;
    println!(
        "{} Deleted {} orphaned files, freed {}.",
        style("✔").green(),
        style(deleted_files).cyan(),
        style(HumanBytes(deleted_bytes)).green()
    );

    Ok(())
}
