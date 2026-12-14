use crate::config::{self, CachedWallpaper, Config};
use crate::model::{Output, Rect};
use crate::nasa;
use std::fs::OpenOptions;
use x11rb::protocol::xinerama::ConnectionExt as _;
use rand::{RngCore, rngs::OsRng, seq::SliceRandom};
use std::collections::HashSet;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const MIN_DIMENSION: usize = 512;

fn collect(directory: &Path, images: &mut Vec<PathBuf>, verbose: bool) -> std::io::Result<()> {
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let path = entry.path();
        if kind.is_dir() {
            collect(&path, images, verbose)?;
        } else if (kind.is_file() || (kind.is_symlink() && path.is_file()))
            && path.extension().and_then(|e| e.to_str()).is_some_and(|e|
                matches!(e.to_ascii_lowercase().as_str(), "jpg" | "jpeg" | "png" | "webp" | "bmp"))
        {
            match imagesize::size(&path) {
                Ok(size) if size.width >= MIN_DIMENSION && size.height >= MIN_DIMENSION => {
                    images.push(path);
                }
                Ok(size) if verbose => {
                    eprintln!("Skipping wallpaper {}: {}x{} (minimum {MIN_DIMENSION}x{MIN_DIMENSION})",
                        path.display(), size.width, size.height);
                }
                Err(error) if verbose => {
                    eprintln!("Skipping wallpaper {}: {error:?}", path.display());
                }
                _ => (),
            }
        }
    }
    Ok(())
}

fn cache_dir(config_path: &Path) -> PathBuf {
    config_path.parent().unwrap_or_else(|| Path::new(".")).join("misty-displays")
}

/// Only application-generated, single-component filenames are eligible for
/// cache lookup and orphan cleanup.
fn cache_path(directory: &Path, wallpaper: &CachedWallpaper) -> Result<PathBuf, String> {
    let name = &wallpaper.file;
    let valid = name.strip_prefix("wallpaper-").and_then(|rest| rest.split_once('.'))
        .is_some_and(|(id, ext)| id.len() == 16 && id.bytes().all(|b| b.is_ascii_hexdigit())
            && matches!(ext, "jpg" | "jpeg" | "png" | "webp" | "bmp"));
    if !valid { return Err(format!("Invalid cached wallpaper filename: {name}")); }
    Ok(directory.join(name))
}

/// Newly created images are removed on failure. Successfully published
/// filenames remain available for future per-display refreshes.
struct Batch {
    paths: Vec<PathBuf>,
    committed: bool,
}

impl Batch {
    fn new() -> Self { Self { paths: Vec::new(), committed: false } }

    fn reserve(&mut self, directory: &Path, ext: &str) -> Result<PathBuf, Box<dyn Error>> {
        fs::create_dir_all(directory)?;
        loop {
            let path = directory.join(format!("wallpaper-{:016x}.{ext}", OsRng.next_u64()));
            match OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(_) => { self.paths.push(path.clone()); return Ok(path); }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => (),
                Err(error) => return Err(error.into()),
            }
        }
    }
}

impl Drop for Batch {
    fn drop(&mut self) {
        if !self.committed {
            for path in &self.paths { let _ = fs::remove_file(path); }
        }
    }
}

/// A feh image list follows Xinerama's screen order, not RandR output
/// enumeration or the logical grid. Match each Xinerama rectangle exactly.
fn screen_order(config: &Config, outputs: &[Output]) -> Result<Vec<usize>, Box<dyn Error>> {
    let mut active = Vec::new();
    for output in outputs.iter().filter(|o| o.rect.is_some()) {
        if !output.connected {
            return Err(format!("{} is disconnected but still active; run --setup first", output.name).into());
        }
        let id = output.identity.as_ref().ok_or("Active output lacks an EDID identity")?;
        let index = config.displays.iter().position(|d| d.id == *id)
            .ok_or("Active output is missing from the configuration")?;
        active.push((output.rect.unwrap(), index));
    }
    if active.is_empty() { return Err("No active displays for wallpaper".into()); }
    if active.len() == 1 { return Ok(vec![active[0].1]); }

    let (conn, _) = x11rb::connect(None)?;
    let screens = conn.xinerama_query_screens()?.reply()?.screen_info;
    if screens.len() != active.len() {
        return Err("Xinerama and RandR disagree on the active screen count; run --setup first".into());
    }
    let mut order = Vec::new();
    for screen in screens {
        let rect = Rect {
            x: i32::from(screen.x_org), y: i32::from(screen.y_org),
            width: i32::from(screen.width), height: i32::from(screen.height),
        };
        let matching: Vec<_> = active.iter().filter(|(r, _)| *r == rect)
            .map(|(_, index)| *index).collect();
        if matching.len() != 1 || order.contains(&matching[0]) {
            return Err("Xinerama and RandR screen rectangles do not match uniquely".into());
        }
        order.push(matching[0]);
    }
    Ok(order)
}

fn local_sources(directory: &Path, count: usize, excluded: &HashSet<String>, verbose: bool)
    -> Result<Vec<PathBuf>, Box<dyn Error>>
{
    let mut images = Vec::new();
    collect(directory, &mut images, verbose)?;
    if images.is_empty() {
        return Err(format!("No eligible local wallpapers in {}", directory.display()).into());
    }
    // A single-display refresh also avoids the already displayed sources,
    // where possible. If the fallback collection is small, allow reuse.
    let mut unused: Vec<_> = images.iter().filter(|p| !excluded.contains(&p.to_string_lossy().into_owned()))
        .cloned().collect();
    if unused.len() < count { unused = images; }
    unused.shuffle(&mut OsRng);
    if unused.len() < count {
        eprintln!("misty-displays: only {} eligible local images for {count} displays; repeating images",
            unused.len());
    }
    Ok(unused.into_iter().cycle().take(count).collect())
}

fn verify_image(path: &Path) -> Result<(), Box<dyn Error>> {
    let size = imagesize::size(path)
        .map_err(|error| format!("Cannot read image dimensions: {}: {error:?}", path.display()))?;
    if size.width < MIN_DIMENSION || size.height < MIN_DIMENSION {
        return Err(format!("Image too small: {} ({}x{})", path.display(), size.width, size.height).into());
    }
    Ok(())
}

fn stage_nasa(directory: &Path, urls: &[String], verbose: bool)
    -> Result<(Batch, Vec<CachedWallpaper>), Box<dyn Error>>
{
    let mut batch = Batch::new();
    let mut entries = Vec::new();
    for url in urls {
        let path = batch.reserve(directory, "png")?;
        entries.push(CachedWallpaper {
            file: path.file_name().unwrap().to_string_lossy().into_owned(),
            source: url.clone(),
        });
    }
    nasa::download(urls, &batch.paths, verbose)?;
    for path in &batch.paths { verify_image(path)?; }
    Ok((batch, entries))
}

fn stage_local(directory: &Path, images: &[PathBuf])
    -> Result<(Batch, Vec<CachedWallpaper>), Box<dyn Error>>
{
    let mut batch = Batch::new();
    let mut entries = Vec::new();
    for source in images {
        let ext = source.extension().and_then(|e| e.to_str())
            .ok_or("Wallpaper has no recognized extension")?.to_ascii_lowercase();
        let path = batch.reserve(directory, &ext)?;
        fs::copy(source, &path)?;
        entries.push(CachedWallpaper {
            file: path.file_name().unwrap().to_string_lossy().into_owned(),
            source: source.to_string_lossy().into_owned(),
        });
    }
    Ok((batch, entries))
}

fn set_wallpapers(config: &Config, order: &[usize], paths: &[PathBuf], verbose: bool)
    -> Result<(), Box<dyn Error>>
{
    let mut command = Command::new("feh");
    command.args(["--no-fehbg", "--bg-fill"]).args(paths);
    if verbose {
        for (&index, path) in order.iter().zip(paths) {
            println!("{}: {}", config.displays[index].name, path.display());
        }
        println!("{command:?}");
    }
    let status = command.status()?;
    if !status.success() { return Err(format!("feh failed: {status}").into()); }
    Ok(())
}

/// Resolve an assignment without selecting or fetching an image.
fn cached_display_path(directory: &Path, config: &Config, index: usize)
    -> Result<PathBuf, Box<dyn Error>>
{
    let display = &config.displays[index];
    let wallpaper = display.wallpaper.as_ref().ok_or_else(||
        format!("{} has no cached wallpaper", display.name))?;
    let path = cache_path(directory, wallpaper)?;
    if !path.is_file() {
        return Err(format!("Cached wallpaper for {} is missing", display.name).into());
    }
    Ok(path)
}

fn cached_paths(directory: &Path, config: &Config, order: &[usize])
    -> Result<Vec<PathBuf>, Box<dyn Error>>
{
    order.iter().map(|&index| cached_display_path(directory, config, index)).collect()
}

/// Restore existing assignments without selecting or fetching new images.
pub fn restore(config_path: &Path, config: &Config, outputs: &[Output], verbose: bool)
    -> Result<(), Box<dyn Error>>
{
    let order = screen_order(config, outputs)?;
    match cached_paths(&cache_dir(config_path), config, &order) {
        Ok(paths) => set_wallpapers(config, &order, &paths, verbose),
        Err(error) => {
            eprintln!("misty-displays: {error}; wallpapers unchanged; use --wallpaper to refresh");
            Ok(())
        }
    }
}

pub fn update(config_path: &Path, config: &mut Config, outputs: &[Output],
    selector: Option<&str>, dry_run: bool, verbose: bool) -> Result<(), Box<dyn Error>>
{
    let directory = cache_dir(config_path);
    let order = screen_order(config, outputs)?;
    let selected = match selector {
        Some(id) => {
            let index = config.select(id, outputs)?;
            if !order.contains(&index) {
                return Err(format!("Display {id} is not active").into());
            }
            vec![index]
        }
        None => order.clone(),
    };
    let mut excluded = HashSet::new();
    if selector.is_some() {
        for &index in &order {
            let display = &config.displays[index];
            if let Some(wallpaper) = &display.wallpaper {
                excluded.insert(wallpaper.source.clone());
            }
            if !selected.contains(&index) {
                let path = cached_display_path(&directory, config, index)
                    .map_err(|error| format!("{error}; run --wallpaper once for all displays"))?;
                if dry_run || verbose { println!("Keep {}: {}", display.name, path.display()); }
            }
        }
    }
    let urls = nasa::recent(selected.len(), &excluded, verbose);
    if dry_run {
        match urls {
            Ok(urls) => {
                for (&index, url) in selected.iter().zip(&urls) {
                    println!("Would download for {}: {url}", config.displays[index].name);
                }
                println!("Would fall back to {} if any download failed.", config.wallpaper_dir.display());
            }
            Err(error) => {
                eprintln!("misty-displays: NASA unavailable: {error}; using local wallpapers");
                for (&index, source) in selected.iter().zip(local_sources(
                    &config.wallpaper_dir, selected.len(), &excluded, verbose
                )?) {
                    println!("Would select for {}: {}", config.displays[index].name, source.display());
                }
            }
        }
        println!("Would update cache in {} and set wallpapers with feh.", directory.display());
        return Ok(());
    }

    let nasa_images = urls.and_then(|urls| stage_nasa(&directory, &urls, verbose));
    let (mut batch, replacements) = match nasa_images {
        Ok(images) => images,
        Err(error) => {
            eprintln!("misty-displays: NASA unavailable: {error}; using local wallpapers");
            let sources = local_sources(&config.wallpaper_dir, selected.len(), &excluded, verbose)?;
            stage_local(&directory, &sources)?
        }
    };

    let mut desired = config.clone();
    for (&index, wallpaper) in selected.iter().zip(replacements) {
        desired.displays[index].wallpaper = Some(wallpaper);
    }
    let paths = cached_paths(&directory, &desired, &order)?;
    set_wallpapers(&desired, &order, &paths, verbose)?;

    // Only after feh succeeds do we publish new assignments. Keep offline
    // displays' references and delete superseded application-generated files.
    config::save(config_path, &desired)?;
    batch.committed = true;
    let retained: HashSet<_> = desired.displays.iter().filter_map(|d| d.wallpaper.as_ref())
        .map(|w| w.file.as_str()).collect();
    for old in config.displays.iter().filter_map(|d| d.wallpaper.as_ref()) {
        if retained.contains(old.file.as_str()) { continue; }
        if let Ok(path) = cache_path(&directory, old) {
            if let Err(error) = fs::remove_file(&path) {
                if error.kind() != std::io::ErrorKind::NotFound {
                    eprintln!("misty-displays: cannot delete {}: {error}", path.display());
                }
            }
        }
    }
    *config = desired;
    Ok(())
}
