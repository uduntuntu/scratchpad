use crate::config::{Config, connected};
use crate::model::{Alignment, Direction, Output, Rect, Rotation};
use std::collections::{HashSet, VecDeque};

#[derive(Clone, Debug)]
pub struct Placement {
    pub id: String,
    pub name: String,
    pub rect: Rect,
    pub rotation: Rotation,
    pub primary: bool,
}

#[derive(Debug)]
pub struct Plan {
    pub placements: Vec<Placement>,
    pub disable: Vec<String>,
}

type Edge = (usize, i32, i32);

fn reachable(graph: &[Vec<Edge>], start: usize) -> HashSet<usize> {
    let mut seen = HashSet::from([start]);
    let mut queue = VecDeque::from([start]);
    while let Some(i) = queue.pop_front() {
        for &(j, _, _) in &graph[i] {
            if seen.insert(j) { queue.push_back(j); }
        }
    }
    seen
}

fn add_edge(
    graph: &mut [Vec<Edge>], config: &Config, indices: &[usize],
    dimensions: &[(i32,i32)], a: usize, b: usize, direction: Direction,
) -> Result<(), String> {
    let left = &config.displays[indices[a]];
    let right = &config.displays[indices[b]];
    let first = left.align.get(direction);
    let second = right.align.get(direction.opposite());
    if let (Some(a), Some(b)) = (first, second) {
        if a != b {
            return Err(format!("Conflicting alignments between {} and {}", left.name, right.name));
        }
    }
    let alignment = first.or(second).unwrap_or(Alignment::Start);
    let (aw, ah) = dimensions[a];
    let (bw, bh) = dimensions[b];
    let (dx, dy) = match direction {
        Direction::Right => (aw, alignment.offset(ah, bh)),
        Direction::Left => (-bw, alignment.offset(ah, bh)),
        Direction::Down => (alignment.offset(aw, bw), ah),
        Direction::Up => (alignment.offset(aw, bw), -bh),
    };
    graph[a].push((b, dx, dy));
    graph[b].push((a, -dx, -dy));
    Ok(())
}

pub fn calculate(config: &Config, outputs: &[Output]) -> Result<Plan, String> {
    config.validate()?;
    let available = connected(outputs)?;
    let mut indices: Vec<_> = config.displays.iter().enumerate()
        .filter(|(_, d)| available.contains_key(d.id.as_str())).map(|(i, _)| i).collect();
    indices.sort_by_key(|&i| (config.displays[i].y, config.displays[i].x));
    if indices.is_empty() { return Err("No connected displays; refusing to disable all outputs".into()); }
    let mut dimensions = Vec::new();
    for &i in &indices {
        let d = &config.displays[i];
        let output = available[d.id.as_str()];
        let (w,h) = output.preferred.ok_or_else(|| format!("{} has no preferred native mode", output.name))?;
        dimensions.push(d.rotation.dimensions(w,h));
    }

    // Consecutive connected displays in each row and column share an edge.
    // Empty cells and offline entries do not consume pixels.
    let mut graph = vec![Vec::new(); indices.len()];
    for (a, &i) in indices.iter().enumerate() {
        let left = &config.displays[i];
        for direction in [Direction::Right, Direction::Down] {
            let (dx,dy) = direction.delta();
            let nearest = indices.iter().enumerate().filter_map(|(b, &j)| {
                let right = &config.displays[j];
                let x = right.x - left.x;
                let y = right.y - left.y;
                let distance = x * dx + y * dy;
                (distance > 0 && x * dy == y * dx).then_some((distance,b))
            }).min();
            if let Some((_, b)) = nearest {
                add_edge(&mut graph, config, &indices, &dimensions, a, b, direction)?;
            }
        }
    }

    // A diagonal-only component has no direct row/column constraint.
    // Attach it to the nearest grid cell of the connected component,
    // preferring vertical attachment for an equal horizontal/vertical distance.
    loop {
        let seen = reachable(&graph, 0);
        if seen.len() == indices.len() { break; }
        let mut nearest = None;
        for a in 0..indices.len() {
            if !seen.contains(&a) { continue; }
            for b in 0..indices.len() {
                if seen.contains(&b) { continue; }
                let da = &config.displays[indices[a]];
                let db = &config.displays[indices[b]];
                let dx = db.x - da.x;
                let dy = db.y - da.y;
                let candidate = (dx.abs() + dy.abs(), a, b, dx, dy);
                if nearest.is_none_or(|old| candidate < old) { nearest = Some(candidate); }
            }
        }
        let (_, a, b, dx, dy) = nearest.ok_or("Cannot join layout components")?;
        let direction = if dx.abs() > dy.abs() {
            if dx > 0 { Direction::Right } else { Direction::Left }
        } else if dy > 0 { Direction::Down } else { Direction::Up };
        add_edge(&mut graph, config, &indices, &dimensions, a, b, direction)?;
    }

    let mut positions = vec![None; indices.len()];
    positions[0] = Some((0i32,0i32));
    let mut queue = VecDeque::from([0]);
    while let Some(a) = queue.pop_front() {
        let (x,y) = positions[a].unwrap();
        for &(b,dx,dy) in &graph[a] {
            let expected = (x + dx, y + dy);
            match positions[b] {
                Some(position) if position != expected => {
                    return Err("Grid alignment constraints are inconsistent; adjust the grid or alignment".into());
                }
                Some(_) => (),
                None => { positions[b] = Some(expected); queue.push_back(b); }
            }
        }
    }
    let min_x = positions.iter().flatten().map(|p| p.0).min().unwrap();
    let min_y = positions.iter().flatten().map(|p| p.1).min().unwrap();
    let primary = config.primary.as_ref().filter(|id| available.contains_key(id.as_str()))
        .cloned()
        .or_else(|| outputs.iter().find(|o| o.connected && o.primary).and_then(|o| o.identity.clone()))
        .unwrap_or_else(|| config.displays[indices[0]].id.clone());

    let placements: Vec<_> = indices.iter().enumerate().map(|(n, &i)| {
        let d = &config.displays[i];
        let (x,y) = positions[n].unwrap();
        let (width,height) = dimensions[n];
        Placement { id: d.id.clone(), name: available[d.id.as_str()].name.clone(),
            rect: Rect { x: x-min_x, y: y-min_y, width, height },
            rotation: d.rotation, primary: d.id == primary }
    }).collect();
    for (i,a) in placements.iter().enumerate() {
        if a.rect.right() > 32767 || a.rect.bottom() > 32767 {
            return Err("Layout exceeds the RandR coordinate range".into());
        }
        for b in &placements[i+1..] {
            if a.rect.overlaps(b.rect) {
                return Err(format!("Calculated geometry overlaps: {} and {}", a.name, b.name));
            }
        }
    }
    let disable = outputs.iter().filter(|o| !o.connected && o.rect.is_some())
        .map(|o| o.name.clone()).collect();
    Ok(Plan { placements, disable })
}

impl Plan {
    pub fn args(&self) -> Vec<String> {
        let mut args = Vec::new();
        for name in &self.disable {
            args.extend(["--output".to_owned(), name.clone(), "--off".to_owned()]);
        }
        for p in &self.placements {
            args.extend([
                "--output".to_owned(), p.name.clone(),
                "--preferred".to_owned(), "--rotate".to_owned(), p.rotation.to_string(),
                "--reflect".to_owned(), "normal".to_owned(),
                "--transform".to_owned(), "none".to_owned(),
                "--pos".to_owned(), format!("{}x{}", p.rect.x, p.rect.y),
            ]);
            if p.primary { args.push("--primary".to_owned()); }
        }
        args
    }

    pub fn verify(&self, outputs: &[Output]) -> Result<(), String> {
        for p in &self.placements {
            let output = outputs.iter().find(|o| o.name == p.name)
                .ok_or_else(|| format!("Output {} disappeared during setup", p.name))?;
            if !output.connected || output.identity.as_deref() != Some(p.id.as_str())
                || output.rect != Some(p.rect) || output.rotation != p.rotation
                || output.primary != p.primary || !output.native_active {
                return Err(format!("RandR state differs from requested setup on {}", p.name));
            }
        }
        for output in outputs.iter().filter(|o| o.rect.is_some()) {
            if !self.placements.iter().any(|p| p.name == output.name) {
                return Err(format!("Unexpected active output: {}", output.name));
            }
        }
        if outputs.iter().any(|o| o.connected &&
            !self.placements.iter().any(|p| p.name == o.name)) {
            return Err("A new display appeared during setup; retry".into());
        }
        Ok(())
    }
}
