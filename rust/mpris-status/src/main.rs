//! Displays the current media playback status through MPRIS.
//!
//! Reports fullscreen playback through exit status:
//! 0 for fullscreen playback, 1 for no match, 2 for a query error.

use mpris::{PlaybackStatus, PlayerFinder};
use serde_json::Value;
use std::error::Error;
use std::process::{Command, ExitCode};
use std::time::Duration;

fn format_playback_time(duration: Duration) -> String {
    let seconds = duration.as_secs();
    let hours = seconds / 3600;
    let minutes = (seconds % 3600) / 60;
    let seconds = seconds % 60;

    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes:02}:{seconds:02}")
    }
}

fn is_fullscreen(node: &Value, title: &str) -> bool {
    if !node["window"].is_null()
        && node["fullscreen_mode"].as_u64().unwrap_or(0) > 0
        && node["name"]
            .as_str()
            .is_some_and(|name| name.contains(title))
    {
        return true;
    }

    for key in ["nodes", "floating_nodes"] {
        if let Some(children) = node[key].as_array() {
            if children.iter().any(|child| is_fullscreen(child, title)) {
                return true;
            }
        }
    }
    false
}

fn i3_tree() -> Result<Value, Box<dyn Error>> {
    let output = Command::new("i3-msg").args(["-t", "get_tree"]).output()?;
    if !output.status.success() {
        return Err(format!(
            "i3-msg failed ({}): {}",
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        )
        .into());
    }
    let tree: Value = serde_json::from_slice(&output.stdout)?;
    if tree["type"] != "root" {
        return Err("Unexpected i3 tree response".into());
    }
    Ok(tree)
}

fn playback_status() -> Result<bool, Box<dyn Error>> {
    let finder = PlayerFinder::new()?;
    let mut tree = None;
    let mut displayed = false;

    for player in finder.find_all()? {
        let playing = match player.get_playback_status()? {
            PlaybackStatus::Playing => true,
            PlaybackStatus::Paused => false,
            _ => continue,
        };
        let metadata = player.get_metadata()?;
        let title = metadata.title();

        // Keep the first playing or paused player as the i3blocks display.
        if !displayed {
            let status = if playing { "▶" } else { "⏸" };
            let label = title.unwrap_or("Unknown title");
            let position = player
                .get_position()
                .map(format_playback_time)
                .unwrap_or_else(|_| "--:--".to_string());
            let length = metadata
                .length()
                .map(format_playback_time)
                .unwrap_or_else(|| "--:--".to_string());

            println!("{status} {label} · {position} ({length})");
            displayed = true;
        }

        if let Some(title) = title.filter(|t| playing && !t.trim().is_empty()) {
            if tree.is_none() {
                tree = Some(i3_tree()?);
            }
            if tree.as_ref().is_some_and(|root| is_fullscreen(root, title)) {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

fn main() -> ExitCode {
    match playback_status() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::from(2)
        }
    }
}
