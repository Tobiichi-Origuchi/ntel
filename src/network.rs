use anyhow::Result;
use reqwest::Client;
use std::time::{Duration, Instant};

/// Probe all CDNs concurrently, return URLs sorted by latency (fastest first).
pub async fn sort_cdns_by_latency(urls: &[&str], client: &Client) -> Result<Vec<String>> {
    if urls.is_empty() {
        anyhow::bail!("No CDN URLs provided");
    }

    if urls.len() == 1 {
        return Ok(vec![urls[0].to_string()]);
    }

    println!("Testing CDN latencies...");

    let mut tasks = tokio::task::JoinSet::new();
    for &url in urls {
        let client = client.clone();
        let test_url = format!("{}/Version/Windows/config.xml", url);
        let url_string = url.to_string();
        tasks.spawn(async move {
            let start = Instant::now();
            match client.head(&test_url).send().await {
                Ok(resp) if resp.status().is_success() => {
                    let elapsed = start.elapsed();
                    println!("- {} : {:?}", url_string, elapsed);
                    (url_string, elapsed)
                }
                Ok(resp) => {
                    println!(
                        "- {} : Failed with status {}",
                        url_string,
                        resp.status()
                    );
                    (url_string, Duration::from_secs(999))
                }
                Err(e) => {
                    println!("- {} : Error - {}", url_string, e);
                    (url_string, Duration::from_secs(999))
                }
            }
        });
    }

    let mut results = Vec::new();
    while let Some(res) = tasks.join_next().await {
        match res {
            Ok(pair) => results.push(pair),
            Err(e) => anyhow::bail!("CDN latency task panicked: {}", e),
        }
    }

    results.sort_by_key(|a| a.1);

    let sorted_urls: Vec<String> = results.into_iter().map(|(url, _)| url).collect();

    if sorted_urls.is_empty() {
        println!("Warning: All CDN speed tests failed. Falling back to default order.");
        Ok(urls.iter().map(|s| s.to_string()).collect())
    } else {
        println!("Selected fastest CDN: {}", sorted_urls[0]);
        Ok(sorted_urls)
    }
}
