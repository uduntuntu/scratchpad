use crate::config::Config;
use crate::layout::Plan;
use crate::model::{Output, Rect};
use std::collections::BTreeMap;

pub fn inspect(outputs: &[Output]) {
    for o in outputs {
        println!("{}: {}{}", o.name, if o.connected {"connected"} else {"disconnected"},
            if o.primary {" primary"} else {""});
        if let Some(model) = &o.monitor_model { println!("  Model: {model}"); }
        if let Some(id) = &o.identity { println!("  EDID: {id}"); }
        if let Some((w,h)) = o.preferred { println!("  Preferred: {w}x{h}"); }
        if let Some(r) = o.rect {
            println!("  Active: {}x{} at ({}, {}), rotation {}, native: {}",
                r.width, r.height, r.x, r.y, o.rotation, o.native_active);
        } else { println!("  Inactive"); }
    }
}

pub fn grid(config: &Config, outputs: &[Output]) {
    let mut rows = BTreeMap::<i32, Vec<_>>::new();
    for d in &config.displays { rows.entry(d.y).or_default().push(d); }
    println!("Logical grid (x, y):");
    for (y, mut cells) in rows {
        cells.sort_by_key(|d| d.x);
        print!("y={y}:");
        let mut previous = None;
        for d in cells {
            if let Some(x) = previous {
                if d.x > x + 1 { print!("  [empty x={}..{}]", x + 1, d.x - 1); }
            }
            let state = match outputs.iter().find(|o| o.connected && o.identity.as_deref() == Some(d.id.as_str())) {
                Some(o) if o.rect.is_some() => "active",
                Some(_) => "connected/inactive",
                None => "inactive",
            };
            print!("  [x={} {} {} {}{}]", d.x, d.name, d.rotation, state,
                if config.primary.as_ref() == Some(&d.id) {" primary"} else {""});
            previous = Some(d.x);
        }
        println!();
    }
}

pub fn current(outputs: &[Output]) {
    let entries: Vec<_> = outputs.iter().filter_map(|o| {
        o.rect.map(|r| (o.name.as_str(), o.monitor_model.as_deref(), r, o.connected))
    }).collect();
    draw(&entries);
}

pub fn planned(plan: &Plan, outputs: &[Output]) {
    let entries: Vec<_> = plan.placements.iter().map(|p| {
        let model = outputs.iter().find(|o| o.identity.as_deref() == Some(p.id.as_str()))
            .and_then(|o| o.monitor_model.as_deref());
        (p.name.as_str(), model, p.rect, true)
    }).collect();
    draw(&entries);
}

fn draw(entries: &[(&str, Option<&str>, Rect, bool)]) {
    if entries.is_empty() {
        println!("No active displays.");
        return;
    }
    let mut entries = entries.to_vec();
    entries.sort_by(|a, b| (a.2.x, a.2.y, a.0).cmp(&(b.2.x, b.2.y, b.0)));
    let min_x = entries.iter().map(|(_, _, r, _)| r.x).min().unwrap();
    let min_y = entries.iter().map(|(_, _, r, _)| r.y).min().unwrap();
    let width = entries.iter().map(|(_, _, r, _)| r.right()).max().unwrap() - min_x;
    let height = entries.iter().map(|(_, _, r, _)| r.bottom()).max().unwrap() - min_y;

    // Keep pixel proportions, compensating for terminal characters that are
    // approximately twice as tall as they are wide. Include the outer border.
    let columns = std::env::var("COLUMNS").ok().and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(80).clamp(20, 240);
    let scale = ((columns - 1) as f64 / width as f64)
        .min(59.0 * 2.0 / height as f64);
    let w = (width as f64 * scale).ceil().max(1.0) as usize;
    let h = (height as f64 * scale / 2.0).ceil().max(1.0) as usize;

    // A bit for each cardinal direction allows adjacent screens to share
    // borders and preserves the orientation of corners and intersections.
    const UP: u8 = 1;
    const RIGHT: u8 = 2;
    const DOWN: u8 = 4;
    const LEFT: u8 = 8;
    let mut borders = vec![vec![0u8; w + 1]; h + 1];
    let mut rectangles = Vec::new();

    for &(name, _, r, _) in &entries {
        let x1 = (((r.x - min_x) as f64 * scale).round() as usize).min(w - 1);
        let y1 = (((r.y - min_y) as f64 * scale / 2.0).round() as usize).min(h - 1);
        let x2 = (((r.right() - min_x) as f64 * scale).round() as usize)
            .max(x1 + 1).min(w);
        let y2 = (((r.bottom() - min_y) as f64 * scale / 2.0).round() as usize)
            .max(y1 + 1).min(h);

        for x in x1..x2 {
            for y in [y1, y2] {
                borders[y][x] |= RIGHT;
                borders[y][x + 1] |= LEFT;
            }
        }
        for y in y1..y2 {
            for x in [x1, x2] {
                borders[y][x] |= DOWN;
                borders[y + 1][x] |= UP;
            }
        }
        rectangles.push((name, x1, y1, x2, y2));
    }

    // Indexed by the UP | RIGHT | DOWN | LEFT direction mask.
    const BOX_DRAWING: [char; 16] = [
        ' ', '╵', '╶', '└', '╷', '│', '┌', '├',
        '╴', '┘', '─', '┴', '┐', '┤', '┬', '┼',
    ];
    let mut canvas: Vec<Vec<char>> = borders.iter().map(|row| {
        row.iter().map(|&line| BOX_DRAWING[usize::from(line)]).collect()
    }).collect();

    for (name, x1, y1, x2, y2) in rectangles {
        let label: Vec<char> = name.chars().collect();
        let interior_width = x2 - x1 - 1;
        if label.len() > interior_width || y2 - y1 < 2 {
            continue;
        }
        let start = x1 + 1 + (interior_width - label.len()) / 2;
        let y = y1 + (y2 - y1) / 2;
        let space = &mut canvas[y][start..start + label.len()];
        if space.iter().all(|&c| c == ' ') {
            space.copy_from_slice(&label);
        }
    }

    println!("{width}x{height} pixel bounding rectangle");
    for row in canvas {
        println!("{}", row.into_iter().collect::<String>().trim_end());
    }
    for (name, model, r, connected) in entries {
        println!("{name}: {}x{} at ({}, {}){}",
            r.width, r.height, r.x, r.y,
            if connected { "" } else { " (disconnected, still active)" });
        if let Some(model) = model {
            println!("  Model: {model}");
        }
    }
}
