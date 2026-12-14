use serde::Deserialize;
use std::collections::HashSet;
use std::error::Error;
use std::path::PathBuf;
use std::process::Command;

const EPIC: &str = "https://epic.gsfc.nasa.gov";

#[derive(Deserialize)]
struct EpicImage {
    image: String,
    date: String,
}

impl EpicImage {
    fn url(&self) -> Option<String> {
        let date = self.date.get(..10)?;
        let bytes = date.as_bytes();
        if bytes[4] != b'-' || bytes[7] != b'-'
            || bytes.iter().enumerate().any(|(i, b)| i != 4 && i != 7 && !b.is_ascii_digit())
            || self.image.is_empty() || self.image.len() > 128
            || !self.image.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        {
            return None;
        }
        let date_path = date.replace('-', "/");
        Some(format!("{EPIC}/archive/natural/{date_path}/png/{}.png", self.image))
    }
}

fn curl() -> Command {
    let mut command = Command::new("curl");
    command.args([
        "--fail", "--silent", "--show-error", "--location",
        "--proto", "=https", "--proto-redir", "=https",
        "--connect-timeout", "15",
    ]);
    command
}

/// The no-date endpoint returns the most recent available date.
/// Sort by capture timestamp, not by the API's response order.
pub fn recent(count: usize, excluded: &HashSet<String>, verbose: bool)
    -> Result<Vec<String>, Box<dyn Error>>
{
    let mut command = curl();
    command.args(["--max-time", "20", "--max-filesize", "2097152"])
        .arg(format!("{EPIC}/api/natural"));
    if verbose { eprintln!("{command:?}"); }
    let response = command.output()?;
    if !response.status.success() {
        return Err(format!("EPIC metadata: {}: {}", response.status,
            String::from_utf8_lossy(&response.stderr).trim()).into());
    }
    let mut images: Vec<EpicImage> = serde_json::from_slice(&response.stdout)?;
    images.sort_by(|a, b| b.date.cmp(&a.date));
    let mut seen = HashSet::new();
    let urls: Vec<_> = images.iter().filter_map(EpicImage::url)
        .filter(|url| !excluded.contains(url) && seen.insert(url.clone()))
        .take(count).collect();
    if urls.len() != count {
        return Err(format!("EPIC latest date has only {} eligible images; {count} required",
            urls.len()).into());
    }
    Ok(urls)
}

/// Download images sequentially in one curl invocation, allowing connection
/// reuse. The caller owns the temporary staging paths.
pub fn download(urls: &[String], paths: &[PathBuf], verbose: bool)
    -> Result<(), Box<dyn Error>>
{
    let mut command = curl();
    command.args([
        "--fail-early",
        "--max-time", "45", "--max-filesize", "33554432",
    ]);
    for (url, path) in urls.iter().zip(paths) {
        command.arg("--output").arg(path).arg("--url").arg(url);
    }
    if verbose { eprintln!("{command:?}"); }
    let status = command.status()?;
    if !status.success() {
        return Err(format!("EPIC image download failed: {status}").into());
    }
    Ok(())
}
