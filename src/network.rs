use anyhow::Result;
use reqwest::Client;
use std::time::{Duration, Instant};

/// 测试给定的 CDN 列表，返回按响应延迟排序的基础 URL 列表（最快的在前面）
pub async fn sort_cdns_by_latency(urls: &[&str]) -> Result<Vec<String>> {
    if urls.is_empty() {
        anyhow::bail!("No CDN URLs provided");
    }

    if urls.len() == 1 {
        return Ok(vec![urls[0].to_string()]);
    }

    let client = Client::builder().timeout(Duration::from_secs(3)).build()?;

    let mut results = Vec::new();

    println!("Testing CDN latencies...");
    for &url in urls {
        let test_url = format!("{}/Version/Windows/config.xml", url);
        let start = Instant::now();

        match client.head(&test_url).send().await {
            Ok(resp) if resp.status().is_success() => {
                let elapsed = start.elapsed();
                println!("- {} : {:?}", url, elapsed);
                results.push((url.to_string(), elapsed));
            }
            Ok(resp) => {
                println!("- {} : Failed with status {}", url, resp.status());
                // 给一个极大的延迟作为惩罚
                results.push((url.to_string(), Duration::from_secs(999)));
            }
            Err(e) => {
                println!("- {} : Error - {}", url, e);
                results.push((url.to_string(), Duration::from_secs(999)));
            }
        }
    }

    // 按照延迟升序排序
    results.sort_by_key(|a| a.1);

    let sorted_urls: Vec<String> = results.into_iter().map(|(url, _)| url).collect();

    if sorted_urls.is_empty() {
        // 保底逻辑，不至于全部挂掉导致直接闪退
        println!("Warning: All CDN speed tests failed. Falling back to default order.");
        Ok(urls.iter().map(|s| s.to_string()).collect())
    } else {
        println!("Selected fastest CDN: {}", sorted_urls[0]);
        Ok(sorted_urls)
    }
}
