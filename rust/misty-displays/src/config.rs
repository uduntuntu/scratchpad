use crate::model::{Alignment, Direction, Output, Rotation};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};
use std::error::Error;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Alignments {
    pub left: Option<Alignment>,
    pub right: Option<Alignment>,
    pub up: Option<Alignment>,
    pub down: Option<Alignment>,
}

impl Alignments {
    pub fn get(&self, direction: Direction) -> Option<Alignment> {
        match direction {
            Direction::Left => self.left, Direction::Right => self.right,
            Direction::Up => self.up, Direction::Down => self.down,
        }
    }
    pub fn set(&mut self, direction: Direction, value: Option<Alignment>) {
        match direction {
            Direction::Left => self.left = value, Direction::Right => self.right = value,
            Direction::Up => self.up = value, Direction::Down => self.down = value,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CachedWallpaper {
    pub file: String,
    pub source: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Display {
    pub id: String,
    pub name: String,
    pub x: i32,
    pub y: i32,
    #[serde(default)]
    pub rotation: Rotation,
    #[serde(default)]
    pub align: Alignments,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wallpaper: Option<CachedWallpaper>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub primary: Option<String>,
    #[serde(default = "default_wallpapers")]
    pub wallpaper_dir: PathBuf,
    #[serde(default)]
    pub displays: Vec<Display>,
}

fn default_wallpapers() -> PathBuf { "/usr/share/backgrounds/gnome".into() }

pub fn default_path() -> Result<PathBuf, Box<dyn Error>> {
    let base = match std::env::var_os("XDG_CONFIG_HOME").filter(|p| !p.is_empty()) {
        Some(path) => PathBuf::from(path),
        None => PathBuf::from(std::env::var_os("HOME").ok_or("HOME is unset")?).join(".config"),
    };
    Ok(base.join("scratchpad/misty-display"))
}

pub fn load(path: &Path) -> Result<Option<Config>, Box<dyn Error>> {
    match fs::read_to_string(path) {
        Ok(source) => {
            let config: Config = toml::from_str(&source)?;
            config.validate()?;
            Ok(Some(config))
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

pub fn save(path: &Path, config: &Config) -> Result<(), Box<dyn Error>> {
    let contents = toml::to_string_pretty(config)?;
    let parent = path.parent().filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)?;
    let temporary = parent.join(format!(".misty-displays-{}.tmp", std::process::id()));
    let mut file = OpenOptions::new().write(true).create_new(true).open(&temporary)?;
    let result = (|| -> std::io::Result<()> {
        file.write_all(contents.as_bytes())?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temporary, path)
    })();
    if result.is_err() { let _ = fs::remove_file(&temporary); }
    result?;
    Ok(())
}

pub fn connected(outputs: &[Output]) -> Result<HashMap<&str, &Output>, String> {
    let mut by_id = HashMap::new();
    for output in outputs.iter().filter(|o| o.connected) {
        let id = output.identity.as_deref().ok_or_else(||
            format!("{} has no usable EDID serial; refusing to guess its identity", output.name))?;
        if by_id.insert(id, output).is_some() {
            return Err(format!("Duplicate EDID identity: {id}"));
        }
    }
    Ok(by_id)
}

impl Config {
    pub fn validate(&self) -> Result<(), String> {
        let mut ids = HashSet::new();
        let mut cells = HashSet::new();
        for display in &self.displays {
            if display.id.is_empty() || !ids.insert(display.id.as_str()) {
                return Err(format!("Empty or duplicate ID: {}", display.id));
            }
            if !(-10000..=10000).contains(&display.x) || !(-10000..=10000).contains(&display.y) {
                return Err(format!("Grid coordinate out of range: {}", display.name));
            }
            if !cells.insert((display.x, display.y)) {
                return Err(format!("Duplicate grid cell: ({}, {})", display.x, display.y));
            }
        }
        if self.primary.as_ref().is_some_and(|id| !ids.contains(id.as_str())) {
            return Err("Primary display is not present in the configuration".into());
        }
        Ok(())
    }

    /// Initialize a logical grid from touching active rectangles.
    /// Disconnected outputs with stale CRTCs are deliberately ignored.
    pub fn bootstrap(outputs: &[Output]) -> Result<Self, String> {
        connected(outputs)?;
        let mut active: Vec<_> = outputs.iter().filter(|o| o.connected && o.rect.is_some()).collect();
        active.sort_by_key(|o| {
            let r = o.rect.unwrap();
            (r.x, r.y, o.name.clone())
        });
        let mut config = Self { wallpaper_dir: default_wallpapers(), ..Self::default() };
        let mut positions = vec![None; active.len()];
        let mut align = vec![Alignments::default(); active.len()];
        let mut next_x = 0;
        for start in 0..active.len() {
            if positions[start].is_some() { continue; }
            positions[start] = Some((next_x, 0));
            let mut queue = VecDeque::from([start]);
            let mut component = Vec::new();
            while let Some(i) = queue.pop_front() {
                component.push(i);
                let a = active[i].rect.unwrap();
                let (x, y) = positions[i].unwrap();
                for j in 0..active.len() {
                    if i == j { continue; }
                    let b = active[j].rect.unwrap();
                    if a.overlaps(b) {
                        return Err("Overlapping active displays cannot be imported into the grid".into());
                    }
                    let Some(direction) = a.adjacency(b) else { continue; };
                    let (dx, dy) = direction.delta();
                    let expected = (x + dx, y + dy);
                    if let Some(existing) = positions[j] {
                        if existing != expected {
                            return Err("Existing display geometry has ambiguous grid adjacency".into());
                        }
                    } else {
                        positions[j] = Some(expected);
                        queue.push_back(j);
                    }
                    // Store the alignment on the right or lower display only.
                    if matches!(direction, Direction::Right | Direction::Down) {
                        let value = if direction.horizontal() {
                            Alignment::infer(b.y - a.y, a.height, b.height)
                        } else {
                            Alignment::infer(b.x - a.x, a.width, b.width)
                        };
                        align[j].set(direction.opposite(), Some(value));
                    }
                }
            }
            let min = component.iter().map(|&i| positions[i].unwrap().0).min().unwrap();
            let shift = next_x - min;
            for &i in &component {
                let (x, y) = positions[i].unwrap();
                positions[i] = Some((x + shift, y));
            }
            next_x = component.iter().map(|&i| positions[i].unwrap().0).max().unwrap() + 1;
        }
        for (i, output) in active.into_iter().enumerate() {
            let (x, y) = positions[i].unwrap();
            let id = output.identity.clone().unwrap();
            if output.primary { config.primary = Some(id.clone()); }
            config.displays.push(Display { id, name: output.name.clone(), x, y,
                rotation: output.rotation, align: align[i].clone(), wallpaper: None });
        }
        config.reconcile(outputs)?;
        Ok(config)
    }

    /// Preserve offline entries. Append newly connected monitors to the grid.
    pub fn reconcile(&mut self, outputs: &[Output]) -> Result<(), String> {
        let by_id = connected(outputs)?;
        for display in &mut self.displays {
            if let Some(output) = by_id.get(display.id.as_str()) {
                display.name = output.name.clone();
            }
        }
        for output in outputs.iter().filter(|o| o.connected) {
            let id = output.identity.as_ref().unwrap();
            if self.displays.iter().any(|d| d.id == *id) { continue; }
            let x = self.displays.iter().map(|d| d.x).max().map_or(0, |x| x + 1);
            let y = self.displays.iter().min_by_key(|d| d.x).map_or(0, |d| d.y);
            self.displays.push(Display { id: id.clone(), name: output.name.clone(), x, y,
                rotation: output.rotation, align: Alignments::default(), wallpaper: None });
        }
        if self.primary.is_none() {
            self.primary = outputs.iter().find(|o| o.connected && o.primary)
                .and_then(|o| o.identity.clone())
                .or_else(|| self.displays.first().map(|d| d.id.clone()));
        }
        self.validate()
    }

    pub fn select(&self, selector: &str, outputs: &[Output]) -> Result<usize, String> {
        // Prefer a complete EDID identity, then a live connector name.
        if let Some(i) = self.displays.iter().position(|d| d.id == selector) { return Ok(i); }
        if let Some(id) = outputs.iter().find(|o| o.connected && o.name == selector)
            .and_then(|o| o.identity.as_ref()) {
            if let Some(i) = self.displays.iter().position(|d| &d.id == id) { return Ok(i); }
        }
        let matches: Vec<_> = self.displays.iter().enumerate().filter(|(_, d)|
            d.name == selector || d.id.splitn(3, ':').nth(2) == Some(selector)
        ).map(|(i, _)| i).collect();
        match matches.as_slice() {
            [index] => Ok(*index),
            [] => Err(format!("Unknown display: {selector}")),
            _ => Err(format!("Ambiguous display: {selector}; use full EDID identity")),
        }
    }

    pub fn neighbor(&self, index: usize, direction: Direction) -> Option<usize> {
        let origin = &self.displays[index];
        let (dx, dy) = direction.delta();
        let candidates = self.displays.iter().enumerate().filter_map(|(i, d)| {
            let x = d.x - origin.x;
            let y = d.y - origin.y;
            let distance = x * dx + y * dy;
            (distance > 0 && x * dy == y * dx).then_some((distance, i))
        });
        candidates.min().map(|(_, i)| i)
    }

    pub fn move_display(
        &mut self,
        index: usize,
        direction: Direction,
        reference: Option<usize>,
    ) -> Result<(), String> {
        if reference == Some(index) {
            return Err("Cannot move a display relative to itself".into());
        }
        let (dx, dy) = direction.delta();
        let old = (self.displays[index].x, self.displays[index].y);
        let origin = reference.map_or(old, |i| (self.displays[i].x, self.displays[i].y));
        let target = (origin.0 + dx, origin.1 + dy);
        if let Some(other) = self.displays.iter().position(|d| (d.x,d.y) == target) {
            self.displays[other].x = old.0;
            self.displays[other].y = old.1;
        }
        self.displays[index].x = target.0;
        self.displays[index].y = target.1;
        self.validate()
    }

    pub fn align_display(&mut self, index: usize, direction: Direction, value: Alignment) -> Result<(), String> {
        let neighbor = self.neighbor(index, direction)
            .ok_or_else(|| format!("No configured display {direction:?} of {}", self.displays[index].name))?;
        self.displays[index].align.set(direction, Some(value));
        self.displays[neighbor].align.set(direction.opposite(), None);
        Ok(())
    }
}
