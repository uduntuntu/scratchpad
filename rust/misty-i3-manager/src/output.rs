use std::{
    collections::BTreeSet,
    env, io,
    path::{Path, PathBuf},
    process::Command,
};

pub struct OutputHandler {
    binary: PathBuf,
    previous: BTreeSet<String>,
}

impl OutputHandler {
    pub fn new() -> io::Result<Self> {
        let home = env::var_os("HOME").ok_or_else(|| io::Error::other("HOME is not set"))?;

        let binary = PathBuf::from(home).join(".local/bin/misty-displays");

        let previous = connected_outputs(&binary)?;

        Ok(Self { binary, previous })
    }

    pub fn handle(&mut self) -> io::Result<Option<String>> {
        let current = connected_outputs(&self.binary)?;

        if current == self.previous {
            return Ok(None);
        }

        let connected = current
            .difference(&self.previous)
            .cloned()
            .collect::<Vec<_>>()
            .join(", ");

        let disconnected = self
            .previous
            .difference(&current)
            .cloned()
            .collect::<Vec<_>>()
            .join(", ");

        self.previous = current;

        let status = Command::new(&self.binary).status()?;

        if !status.success() {
            return Err(io::Error::other(format!("misty-displays failed: {status}")));
        }

        Ok(Some(format!(
            "Output changed: connected=[{connected}], \
             disconnected=[{disconnected}]; misty-displays completed"
        )))
    }
}

fn connected_outputs(binary: &Path) -> io::Result<BTreeSet<String>> {
    let output = Command::new(binary).arg("--inspect").output()?;

    if !output.status.success() {
        return Err(io::Error::other(format!(
            "misty-displays --inspect failed: {}",
            output.status
        )));
    }

    let text = String::from_utf8(output.stdout).map_err(io::Error::other)?;

    Ok(text
        .lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let name = fields.next()?.strip_suffix(':')?;

            match fields.next()? {
                "connected" => Some(name.to_owned()),
                _ => None,
            }
        })
        .collect())
}
