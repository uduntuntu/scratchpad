//! Displays the current media playback status through MPRIS.
//!
//! Designed to provide status information for i3blocks.

use mpris::{PlaybackStatus, PlayerFinder};
use std::error::Error;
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

fn main() -> Result<(), Box<dyn Error>> {
    let finder = PlayerFinder::new()?;

    for player in finder.find_all()? {
        let status = match player.get_playback_status() {
            Ok(PlaybackStatus::Playing) => "▶",
            Ok(PlaybackStatus::Paused) => "⏸",
            _ => continue,
        };

        let metadata = player.get_metadata()?;
        let title = metadata.title().unwrap_or("Unknown title");

        let position = player
            .get_position()
            .map(format_playback_time)
            .unwrap_or_else(|_| "--:--".to_string());

        let length = metadata
            .length()
            .map(format_playback_time)
            .unwrap_or_else(|| "--:--".to_string());

        println!("{status} {title} · {position} ({length})");

        break;
    }

    Ok(())
}
