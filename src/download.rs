use crate::cli::ServerRegion;
use crate::config::AppConfig;
use anyhow::Result;
use indicatif::{HumanBytes, MultiProgress, ProgressBar, ProgressStyle};
use nte_patcher::config::PatcherConfig;
use nte_patcher::manager::DownloadManager;
use nte_patcher::model::ResTask;
use nte_patcher::parser::get_reslist;
use std::path::Path;

pub async fn download_tasks(
    region: &ServerRegion,
    xml_path: &Path,
    config: &AppConfig,
    cdns: &[String],
) -> Result<()> {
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

    let region_game_dir = config.game_dir.join(region.dir_name());

    for (i, cdn) in cdns.iter().enumerate() {
        println!("\nStarting download pipeline using CDN: {}", cdn);

        let patcher_config = PatcherConfig {
            base_url: cdn.clone(),
            bucket_dir: config.bucket_dir.clone(),
            game_dir: region_game_dir.clone(),
            max_concurrent_tasks: config.concurrent_tasks,
            max_concurrent_blocks: config.concurrent_tasks,
            retry_count: 5,
            tcp_keepalive_secs: 60,
        };

        let manager = DownloadManager::new(patcher_config);

        let mp = MultiProgress::new();

        let main_pb = mp.add(ProgressBar::new(total_bytes));
        main_pb.set_style(
            ProgressStyle::default_bar()
                .template(
                    "{spinner:.green} [{elapsed_precise}] [{wide_bar:.cyan/blue}] {bytes}/{total_bytes} ({bytes_per_sec}, ETA: {eta})",
                )?
                .progress_chars("#>-"),
        );

        let mp_clone = mp.clone();
        let main_pb_for_handler = main_pb.clone();

        let handler = move |task: &ResTask| {
            let task_pb = mp_clone.add(ProgressBar::new(task.filesize));
            task_pb.set_style(
                ProgressStyle::default_bar()
                    .template("{spinner:.yellow} [{bar:.magenta/white}] {bytes:>8}/{total_bytes:>8} {msg}")
                    .expect("hardcoded progress template is valid")
                    .progress_chars("=>-"),
            );

            let file_name = Path::new(&task.target_path)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("unknown");
            let display_name = if file_name.len() > 20 {
                format!("...{}", &file_name[file_name.len().saturating_sub(17)..])
            } else {
                file_name.to_string()
            };
            task_pb.set_message(display_name);

            let task_pb_c = task_pb.clone();
            let main_pb_c = main_pb_for_handler.clone();

            let progress_cb = move |bytes: u64| {
                task_pb_c.inc(bytes);
                main_pb_c.inc(bytes);
            };

            let finish_cb = move || {
                task_pb.finish_and_clear();
            };

            (progress_cb, finish_cb)
        };

        let result = manager.start_all(tasks.clone(), handler).await;

        main_pb.finish_with_message(format!("Download attempt {} finished.", i + 1));
        mp.clear()?;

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
