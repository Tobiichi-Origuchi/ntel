use crate::cli::ServerRegion;
use crate::constants::IV;
use anyhow::{Context, Result};
use nte_patcher::crypto::aes_cbc;
use nte_patcher::model::Config;
use nte_patcher::unzip::extract;
use reqwest::Url;
use std::path::{Path, PathBuf};

/// Compute MD5 hash of a file using streaming I/O (no full-file buffer).
async fn compute_md5(path: &Path) -> Result<String> {
    let path = path.to_path_buf();
    tokio::task::spawn_blocking(move || -> Result<String> {
        let file = std::fs::File::open(&path)?;
        let mut reader = std::io::BufReader::new(file);
        let mut ctx = md5::Context::new();
        std::io::copy(&mut reader, &mut ctx)?;
        Ok(format!("{:x}", ctx.finalize()))
    })
    .await?
}

/// Fetch config.xml, download & decrypt ResList.bin.zip → ResList.xml.
pub async fn process_metadata(
    region: &ServerRegion,
    game_dir: &Path,
    cdn_url: &str,
    client: &reqwest::Client,
) -> Result<PathBuf> {
    let constants = region.constants();

    let meta_dir = game_dir.join(region.dir_name());
    tokio::fs::create_dir_all(&meta_dir).await?;

    let config_url = Url::parse(&format!("{}/Version/Windows/config.xml", cdn_url))?;
    println!("\nFetching config for {:?} from: {}", region, config_url);

    let config: Config = nte_patcher::parser::get_config(config_url)
        .await
        .context("Failed to download and parse config.xml")?;

    let expected_hash = &config.extra.listhash;
    let version = config.resversion.to_string();
    println!(
        "Latest Version: {}, Expected ListHash: {}",
        version, expected_hash
    );

    let xml_path = meta_dir.join("ResList.xml");

    if let Ok(local_hash) = compute_md5(&xml_path).await {
        if &local_hash == expected_hash {
            println!("Local ResList.xml matches the latest hash. Skipping decryption!");
            return Ok(xml_path);
        } else {
            println!(
                "Local ResList.xml hash mismatch ({} != {}). Will update.",
                local_hash, expected_hash
            );
        }
    }

    println!("Downloading ResList.bin.zip...");
    let zip_url = format!(
        "{}/Version/Windows/version/{}/ResList.bin.zip",
        cdn_url, version
    );

    let response = client
        .get(&zip_url)
        .send()
        .await?
        .error_for_status()?;
    let zip_data = response.bytes().await?;

    println!("Extracting...");
    let meta_dir_clone = meta_dir.clone();
    let zip_data = zip_data; // move into closure
    tokio::task::spawn_blocking(move || {
        extract(&zip_data, &meta_dir_clone).context("Failed to extract zip")
    })
    .await??;

    println!("Decrypting ResList.bin -> ResList.xml...");
    let bin_path = meta_dir.join("ResList.bin");
    let xml_path_clone = xml_path.clone();
    let bin_path_clone = bin_path.clone();
    tokio::task::spawn_blocking(move || {
        aes_cbc(&bin_path_clone, &xml_path_clone, constants.key, IV)
            .map_err(|e| anyhow::anyhow!("Decryption failed: {:?}", e))
    })
    .await??;

    println!("Verifying decrypted ResList...");
    let local_hash = compute_md5(&xml_path).await?;
    if &local_hash != expected_hash {
        anyhow::bail!(
            "Fatal: Decrypted ResList.xml MD5 mismatch! Expected {}, got {}",
            expected_hash,
            local_hash
        );
    }

    println!("ResList updated successfully for {:?}.", region);

    let _ = tokio::fs::remove_file(&bin_path).await;

    Ok(xml_path)
}
