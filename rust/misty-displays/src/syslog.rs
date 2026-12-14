use crate::model::Output;
use std::collections::BTreeSet;
use std::process::Command;

fn active_state(output: Option<&Output>) -> Option<String> {
    let output = output?;
    let rect = output.rect?;
    Some(format!(
        "{}x{} at ({}, {}), rotation={}, primary={}, native={}, connected={}",
        rect.width, rect.height, rect.x, rect.y, output.rotation,
        output.primary, output.native_active, output.connected,
    ))
}

/// Log verified changes only. A logging failure must not prevent an already
/// applied display configuration from being saved.
pub fn geometry_changes(before: &[Output], after: &[Output]) {
    let names: BTreeSet<_> = before.iter().chain(after.iter())
        .map(|output| output.name.as_str()).collect();

    for name in names {
        let old = active_state(before.iter().find(|output| output.name == name));
        let new = active_state(after.iter().find(|output| output.name == name));
        if old == new {
            continue;
        }
        let message = format!(
            "Display geometry changed: {name}: [{}] -> [{}]",
            old.as_deref().unwrap_or("inactive"),
            new.as_deref().unwrap_or("inactive"),
        );
        match Command::new("logger")
            .args(["--tag", "misty-displays", "--priority", "user.info", "--"])
            .arg(message)
            .status()
        {
            Ok(status) if status.success() => (),
            Ok(status) => {
                eprintln!("misty-displays: syslog logging failed: {status}");
                break;
            }
            Err(error) => {
                eprintln!("misty-displays: syslog logging failed: {error}");
                break;
            }
        }
    }
}
