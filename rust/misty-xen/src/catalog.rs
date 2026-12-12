use crate::command::CommandRunner;

use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};

const CONFIG_DIR: &str = "/etc/xen";

#[derive(Debug)]
pub struct Domain {
    pub name: String,
    pub config: Option<PathBuf>,
    pub id: Option<u32>,
    pub memory: Option<u64>,
    pub vcpus: Option<u32>,
    pub state: Option<String>,
}

impl Domain {
    fn new(name: String) -> Self {
        Self {
            name,
            config: None,
            id: None,
            memory: None,
            vcpus: None,
            state: None,
        }
    }

    pub fn running(&self) -> bool {
        self.id.is_some()
    }
}

fn configured_name(path: &Path) -> io::Result<String> {
    let content = fs::read_to_string(path)?;

    for line in content.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };

        if key.trim() == "name" {
            let value = value.trim();

            for quote in ['"', '\''] {
                if let Some(rest) = value.strip_prefix(quote) {
                    if let Some((name, _)) = rest.split_once(quote) {
                        return Ok(name.to_owned());
                    }
                }
            }
        }
    }

    Err(io::Error::other(format!(
        "Cannot determine domain name: {}",
        path.display()
    )))
}

pub fn discover(runner: &CommandRunner) -> io::Result<Vec<Domain>> {
    let mut domains = BTreeMap::<String, Domain>::new();

    for entry in fs::read_dir(CONFIG_DIR)? {
        let path = entry?.path();

        if !path.is_file() || path.extension().and_then(|v| v.to_str()) != Some("cfg") {
            continue;
        }

        if path.file_name().is_some_and(|v| v == "xl.conf") {
            continue;
        }

        let name = match configured_name(&path) {
            Ok(name) => name,
            Err(error) => {
                eprintln!("{error}");
                continue;
            }
        };

        let domain = domains
            .entry(name.clone())
            .or_insert_with(|| Domain::new(name));

        domain.config = Some(path);
    }

    let output = runner.checked("sudo", &["xl", "list"])?;

    for line in output.lines().skip(1) {
        let fields: Vec<&str> = line.split_whitespace().collect();

        if fields.len() < 5 {
            continue;
        }

        let name = fields[0].to_owned();

        let domain = domains
            .entry(name.clone())
            .or_insert_with(|| Domain::new(name));

        domain.id = fields[1].parse().ok();
        domain.memory = fields[2].parse().ok();
        domain.vcpus = fields[3].parse().ok();
        domain.state = Some(fields[4].to_owned());
    }

    Ok(domains.into_values().collect())
}

pub fn display(domains: &[Domain]) {
    println!(
        "{:>3}  {:<22} {:>5} {:>9} {:>6}  {:<10}",
        "#", "NAME", "DOMID", "MEM (MiB)", "VCPUS", "STATE"
    );

    println!("{}", "─".repeat(68));

    for (index, domain) in domains.iter().enumerate() {
        let id = domain
            .id
            .map(|v| v.to_string())
            .unwrap_or_else(|| "-".into());

        let memory = domain
            .memory
            .map(|v| v.to_string())
            .unwrap_or_else(|| "-".into());

        let vcpus = domain
            .vcpus
            .map(|v| v.to_string())
            .unwrap_or_else(|| "-".into());

        let state = domain.state.as_deref().unwrap_or("Stopped");

        println!(
            "{:>3}  {:<22} {:>5} {:>9} {:>6}  {:<10}",
            index + 1,
            domain.name,
            id,
            memory,
            vcpus,
            state
        );
    }
}
