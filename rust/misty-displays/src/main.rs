mod config;
mod layout;
mod model;
mod nasa;
mod presentation;
mod randr;
mod syslog;
mod wallpaper;

use clap::Parser;
use model::{Alignment, Direction, Rotation};
use std::error::Error;
use std::path::PathBuf;
use std::process::{Command, ExitCode};

#[derive(Parser, Debug)]
#[command(version, about = "Manage native-resolution RandR displays in a persistent logical grid")]
struct Cli {
    /// Inspect live RandR output state, including disconnected active CRTCs.
    #[arg(long)]
    inspect: bool,

    /// Draw live pixel geometry (planned geometry with --dry-run or edits).
    #[arg(long)]
    print: bool,

    /// Show the logical grid, including offline displays.
    #[arg(long)]
    grid: bool,

    /// Apply the display configuration without changing wallpapers.
    #[arg(long)]
    setup: bool,

    /// Refresh all wallpapers, or just the display selected with --display.
    #[arg(long)]
    wallpaper: bool,

    /// Calculate the setup and print its command without making changes.
    #[arg(long)]
    dry_run: bool,

    /// Print commands and configuration path.
    #[arg(long, short)]
    verbose: bool,

    /// Select a display by connector, EDID serial or full EDID identity.
    #[arg(long, value_name = "ID")]
    display: Option<String>,

    /// Move one cell, or move next to a reference display, swapping with the occupant.
    #[arg(long = "move", num_args = 1..=2, value_names = ["DIRECTION", "REFERENCE"], requires = "display", action = clap::ArgAction::Set)]
    move_direction: Option<Vec<String>>,

    /// Align an edge or center with the neighbor in the given direction.
    #[arg(long, num_args = 2, value_names = ["EDGE", "DIRECTION"], requires = "display")]
    align: Option<Vec<String>>,

    /// Change orientation while preserving the native mode.
    #[arg(long, value_parser = ["normal", "left", "right", "inverted"], requires = "display")]
    rotate: Option<String>,

    /// Make the selected display the preferred primary.
    #[arg(long, requires = "display")]
    primary: bool,

    /// Override the default XDG configuration path.
    #[arg(long, value_name = "PATH")]
    config: Option<PathBuf>,
}

fn run() -> Result<(), Box<dyn Error>> {
    let args = Cli::parse();
    let editing = args.move_direction.is_some() || args.align.is_some()
        || args.rotate.is_some() || args.primary;
    if args.display.is_some() && !editing && !args.wallpaper {
        return Err("--display requires --move, --align, --rotate, --primary or --wallpaper".into());
    }
    if args.wallpaper && (args.setup || editing) {
        return Err("--wallpaper cannot be combined with --setup or display edits".into());
    }
    let outputs = randr::query()?;
    if args.inspect { presentation::inspect(&outputs); }

    let read_only = (args.inspect || args.print || args.grid)
        && !args.setup && !args.wallpaper && !args.dry_run && !editing;
    let path = match args.config.clone() {
        Some(path) => path,
        None => config::default_path()?,
    };
    if args.verbose { eprintln!("Configuration: {}", path.display()); }
    if read_only && !args.grid {
        if args.print { presentation::current(&outputs); }
        return Ok(());
    }

    let saved = config::load(&path)?;
    let mut config = match saved {
        Some(config) => config,
        None => config::Config::bootstrap(&outputs)?,
    };
    config.reconcile(&outputs)?;
    if args.wallpaper {
        if args.print { presentation::current(&outputs); }
        if args.grid { return Err("--grid cannot be combined with --wallpaper".into()); }
        return wallpaper::update(
            &path, &mut config, &outputs, args.display.as_deref(), args.dry_run, args.verbose
        );
    }

    if editing {
        let index = config.select(args.display.as_deref().unwrap(), &outputs)?;
        if let Some(values) = args.move_direction.as_deref() {
            let direction = Direction::parse(&values[0])?;
            let reference = values.get(1)
                .map(|selector| config.select(selector, &outputs))
                .transpose()?;
            config.move_display(index, direction, reference)?;
        }
        if let Some(values) = args.align.as_ref() {
            let direction = Direction::parse(&values[1])?;
            let alignment = Alignment::parse(&values[0], direction)?;
            config.align_display(index, direction, alignment)?;
        }
        if let Some(rotation) = args.rotate.as_deref() {
            config.displays[index].rotation = match rotation {
                "normal" => Rotation::Normal, "left" => Rotation::Left,
                "right" => Rotation::Right, "inverted" => Rotation::Inverted,
                _ => unreachable!("checked by clap"),
            };
        }
        if args.primary { config.primary = Some(config.displays[index].id.clone()); }
    }
    if args.grid { presentation::grid(&config, &outputs); }
    if read_only {
        if args.print { presentation::current(&outputs); }
        return Ok(());
    }
    let plan = layout::calculate(&config, &outputs)?;
    if args.print || args.dry_run { presentation::planned(&plan, &outputs); }
    let mut command = Command::new("xrandr");
    command.args(plan.args());
    if args.dry_run || args.verbose { println!("{command:?}"); }
    if args.dry_run {
        if !args.setup {
            println!("Would save {} and restore cached wallpapers after successful setup.", path.display());
        } else {
            println!("Would save {} after successful setup.", path.display());
        }
        return Ok(());
    }
    // Avoid unnecessary RandR changes (and repeated output events) if the
    // geometry already matches. Verify again even after a successful command.
    if plan.verify(&outputs).is_err() {
        let status = command.status()?;
        if !status.success() { return Err(format!("xrandr failed: {status}; configuration not saved").into()); }
    }
    let current = randr::query()?;
    plan.verify(&current).map_err(|message| format!("{message}; configuration not saved"))?;
    syslog::geometry_changes(&outputs, &current);
    config::save(&path, &config)?;
    if args.verbose { eprintln!("Saved {}", path.display()); }
    if !args.setup {
        wallpaper::restore(&path, &config, &current, args.verbose)
            .map_err(|error| format!("Display setup saved; wallpaper restore failed: {error}"))?;
    }
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("misty-displays: {error}");
            ExitCode::FAILURE
        }
    }
}
