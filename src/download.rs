use crate::cli::ServerRegion;
use crate::config::AppConfig;
use anyhow::Result;
use indicatif::{HumanBytes, ProgressBar, ProgressStyle};
use nte_patcher::config::PatcherConfig;
use nte_patcher::manager::DownloadManager;
use nte_patcher::model::ResTask;
use nte_patcher::parser::get_reslist;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

pub async fn download_tasks(
    region: &ServerRegion,
    xml_path: &Path,
    config: &AppConfig,
    cdns: &[String],
) -> Result<()> {
    // 1. 解析 XML 生成任务列表
    println!("Parsing ResList.xml to generate tasks...");
    let reslist = get_reslist(xml_path)?;
    let tasks = ResTask::from_reslist(reslist);

    if tasks.is_empty() {
        println!("No tasks to download. Everything is up-to-date!");
        return Ok(());
    }

    let total_bytes: u64 = tasks.iter().map(|t| t.filesize).sum();
    println!(
        "Tasks generated: {} files, Total size: {}",
        tasks.len(),
        HumanBytes(total_bytes)
    );

    let region_game_dir = config.game_dir.join(format!("{:?}", region).to_lowercase());

    // 2. 灾备重试循环
    for (i, cdn) in cdns.iter().enumerate() {
        println!("\nStarting download pipeline using CDN: {}", cdn);

        let patcher_config = PatcherConfig {
            base_url: cdn.clone(),
            bucket_dir: config.bucket_dir.clone(), // CAS 可以多区服共用同一个 Bucket
            game_dir: region_game_dir.clone(),
            max_concurrent_tasks: config.concurrent_tasks,
            retry_count: 5,
            tcp_keepalive_secs: 60,
        };

        let manager = DownloadManager::new(patcher_config);

        // 3. 配置进度条
        let pb = ProgressBar::new(total_bytes);
        pb.set_style(
            ProgressStyle::default_bar()
                .template(
                    "{spinner:.green} [{elapsed_precise}] [{wide_bar:.cyan/blue}] {bytes}/{total_bytes} ({bytes_per_sec}, ETA: {eta})",
                )?
                .progress_chars("#>-"),
        );

        let pb_clone = pb.clone();
        let current_downloaded = Arc::new(AtomicU64::new(0));
        let current_downloaded_clone = current_downloaded.clone();

        let result = manager
            .start_all(tasks.clone(), move |bytes| {
                // 原子的累加并更新进度条
                current_downloaded_clone.fetch_add(bytes, Ordering::Relaxed);
                pb_clone.inc(bytes);
            })
            .await;

        pb.finish_with_message(format!("Download attempt {} finished.", i + 1));

        match result {
            Ok(_) => {
                println!(
                    "Download and assembly completed successfully for {:?}!",
                    region
                );
                return Ok(());
            }
            Err(e) => {
                println!("\nError during download: {}", e);
                if i < cdns.len() - 1 {
                    println!("-> Triggering Failover to next CDN node in 3 seconds...");
                    tokio::time::sleep(std::time::Duration::from_secs(3)).await;
                } else {
                    anyhow::bail!("Fatal: All CDN attempts failed. Last error: {}", e);
                }
            }
        }
    }

    Ok(())
}
