use crate::cli::ServerRegion;
use crate::constants::{CN_CONSTANTS, GLOBAL_CONSTANTS, IV};
use anyhow::{Context, Result};
use nte_patcher::crypto::aes_cbc;
use nte_patcher::model::Config;
use nte_patcher::unzip::extract;
use reqwest::Url;
use std::fs;
use std::path::{Path, PathBuf};

fn compute_md5(path: &Path) -> Result<String> {
    let data = fs::read(path)?;
    let digest = md5::compute(&data);
    Ok(format!("{:x}", digest))
}

/// 执行单个区服的元数据更新管线，并返回最终准备好的 ResList.xml 的路径
pub async fn process_metadata(
    region: &ServerRegion,
    game_dir: &Path,
    cdn_url: &str,
) -> Result<PathBuf> {
    let constants = match region {
        ServerRegion::Global => &GLOBAL_CONSTANTS,
        ServerRegion::CN => &CN_CONSTANTS,
        ServerRegion::Both => anyhow::bail!("process_metadata should be called per region"),
    };

    let client = reqwest::Client::new();
    let meta_dir = game_dir.join(format!("{:?}", region).to_lowercase());
    fs::create_dir_all(&meta_dir)?;

    // 1. 获取 config.xml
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

    // 2. 本地缓存校验 (增量更新逻辑)
    // compute_md5 内部依赖 fs::read，如果文件不存在会自动返回 Err，直接判断即可
    if let Ok(local_hash) = compute_md5(&xml_path) {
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

    // 3. 下载 ResList.bin.zip
    println!("Downloading ResList.bin.zip...");
    let zip_url = format!(
        "{}/Version/Windows/version/{}/ResList.bin.zip",
        cdn_url, version
    );
    let zip_path = meta_dir.join("ResList.bin.zip");

    let response = client.get(&zip_url).send().await?.error_for_status()?;
    let zip_data = response.bytes().await?;
    fs::write(&zip_path, &zip_data).context("Failed to write ResList.bin.zip")?;

    // 4. 解压
    println!("Extracting...");
    extract(&zip_data, &meta_dir).context("Failed to extract zip")?;

    // 5. 特化解密与 Zlib 解压
    println!("Decrypting ResList.bin -> ResList.xml...");
    let bin_path = meta_dir.join("ResList.bin");
    aes_cbc(&bin_path, &xml_path, constants.key, IV)
        .map_err(|e| anyhow::anyhow!("Decryption failed: {:?}", e))?;

    // 6. 安全校验
    println!("Verifying decrypted ResList...");
    let local_hash = compute_md5(&xml_path)?;
    if &local_hash != expected_hash {
        anyhow::bail!(
            "Fatal: Decrypted ResList.xml MD5 mismatch! Expected {}, got {}",
            expected_hash,
            local_hash
        );
    }

    println!("ResList updated successfully for {:?}.", region);

    // 清理临时文件
    let _ = fs::remove_file(&zip_path);
    let _ = fs::remove_file(&bin_path);

    Ok(xml_path)
}
