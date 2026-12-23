use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub struct ConnectivityResult {
    pub reachable: bool,
    pub latency_ms: Option<u128>,
    pub details: String,
}

pub fn probe(url: &str, timeout_seconds: u64) -> ConnectivityResult {
    let client = match reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(timeout_seconds.clamp(2, 60)))
        .build()
    {
        Ok(client) => client,
        Err(error) => return ConnectivityResult { reachable: false, latency_ms: None, details: error.to_string() },
    };

    let started = Instant::now();
    match client.get(url).send() {
        Ok(response) => {
            let latency = started.elapsed().as_millis();
            let status = response.status();
            ConnectivityResult {
                reachable: status.is_success(),
                latency_ms: Some(latency),
                details: if status.is_success() { format!("HTTP {}", status) } else { format!("Probe returned HTTP {}", status) },
            }
        }
        Err(error) => ConnectivityResult { reachable: false, latency_ms: None, details: error.to_string() },
    }
}
