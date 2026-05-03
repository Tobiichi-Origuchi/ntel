use crate::cli::ServerRegion;
use crate::config::AppConfig;
use anyhow::{Context, Result};
use nte_patcher::model::{ResTask, TaskType};
use nte_patcher::parser::get_reslist;
use std::collections::HashSet;
use std::path::PathBuf;
use tokio::fs;

/// 构建白名单：收集当前所有的有效缓存文件名（形式为 "md5.size"）
pub fn build_whitelist(xml_paths: &[PathBuf]) -> Result<HashSet<String>> {
    let mut live_set = HashSet::new();

    for path in xml_paths {
        if !path.exists() {
            continue;
        }
        let reslist = get_reslist(path).context("Failed to parse ResList.xml")?;
        let tasks = ResTask::from_reslist(reslist);

        for task in tasks {
            match task.task_type {
                TaskType::Normal => {
                    live_set.insert(format!("{}.{}", task.md5, task.filesize));
                }
                TaskType::Block { blocks } => {
                    for block in blocks {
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

/// 执行垃圾回收，清理无用缓存
pub async fn run_gc(config: &AppConfig) -> Result<()> {
    if !config.bucket_dir.exists() {
        return Ok(());
    }

    let regions = match config.region {
        ServerRegion::Both => vec![ServerRegion::Global, ServerRegion::CN],
        _ => vec![config.region.clone()],
    };

    let mut xml_paths = Vec::new();
    for region in regions {
        let region_dir = config.game_dir.join(format!("{:?}", region).to_lowercase());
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

                    let mut should_delete = false;
                    if file_name.starts_with("tmp.") || !live_set.contains(&file_name) {
                        should_delete = true;
                    }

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

            let _ = fs::remove_dir(&shard_path).await;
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
