use crate::{
    command::CommandRunner,
    distribution,
    xen,
};

use std::{
    fs,
    io::{self, Write},
    path::Path,
};

const CONFIG_DIR: &str = "/etc/xen";
const VDI_DIR: &str = "/var/lib/xen/images";

fn prompt(message: &str) -> io::Result<String> {
    print!("{message}");
    io::stdout().flush()?;

    let mut input = String::new();

    if io::stdin().read_line(&mut input)? == 0 {
        return Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            "Input closed",
        ));
    }

    Ok(input.trim().to_owned())
}

fn number(label: &str, default: u32) -> io::Result<u32> {
    loop {
        let input = prompt(&format!("{label} [{default}]: "))?;

        if input.is_empty() {
            return Ok(default);
        }

        if let Ok(value) = input.parse::<u32>()
            && value > 0
        {
            return Ok(value);
        }

        println!("Enter a positive integer.");
    }
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 63
        && name != "Domain-0"
        && name.as_bytes()[0].is_ascii_alphanumeric()
        && name.bytes().all(|c| {
            c.is_ascii_alphanumeric() || c == b'-' || c == b'_'
        })
}

fn domain_config(
    name: &str,
    memory: u32,
    vcpus: u32,
    disk: &str,
    iso: Option<&Path>,
) -> String {
    let mut disks = vec![format!(
        "    \"format=qcow2,backendtype=qdisk,\
         vdev=hda,access=rw,target={disk}\""
    )];

    if let Some(iso) = iso {
        disks.push(format!(
            "    \"format=raw,backendtype=qdisk,\
             vdev=hdc,access=ro,devtype=cdrom,target={}\"",
            iso.display()
        ));
    }

    let boot = if iso.is_some() { "dc" } else { "c" };
    let reboot = if iso.is_some() {
        "destroy"
    } else {
        "restart"
    };

    format!(
        r#"name = "{name}"
type = "hvm"

memory = {memory}
vcpus = {vcpus}

disk = [
{disks}
]

vif = [ "bridge=xenbr0" ]

boot = "{boot}"

vnc = 1
vnclisten = "127.0.0.1"
vncunused = 1

localtime = 0

on_poweroff = "destroy"
on_reboot = "{reboot}"
on_crash = "destroy"
"#,
        disks = disks.join(",\n"),
    )
}

pub fn create_kali(runner: &CommandRunner) -> io::Result<()> {
    println!("\n=== Create Kali machine ===\n");

    let name = prompt("Domain name: ")?;

    if !valid_name(&name) {
        return Err(io::Error::other("Invalid domain name"));
    }

    let config = format!("{CONFIG_DIR}/{name}.cfg");
    let disk = format!("{VDI_DIR}/{name}.qcow2");

    if Path::new(&config).try_exists()?
        || Path::new(&disk).try_exists()?
    {
        return Err(io::Error::other(
            "Machine or virtual disk already exists",
        ));
    }

    let memory = number("Memory (MiB)", 3072)?;
    let vcpus = number("vCPUs", 2)?;
    let capacity = number("Virtual disk (GiB)", 32)?;

    println!("\nDomain:  {name}");
    println!("Memory:  {memory} MiB");
    println!("vCPUs:   {vcpus}");
    println!("Disk:    {capacity} GiB");
    println!("Network: xenbr0");
    println!("Config:  {config}");
    println!("Storage: {disk}");

    if prompt("\nCreate machine? Type yes: ")? != "yes" {
        return Ok(());
    }

    let iso = distribution::kali_weekly(runner)?;

    println!("Starting Xen services...");
    xen::start_services(runner)?;

    let running = runner.checked("sudo", &["xl", "list"])?;

    if running.lines().skip(1).any(|line| {
        line.split_whitespace().next() == Some(name.as_str())
    }) {
        return Err(io::Error::other(
            "A running domain already uses this name",
        ));
    }

    let staging = fs::canonicalize(".sensitive")?
        .join("provisioning")
        .join(&name);

    fs::create_dir_all(&staging)?;

    let persistent_config = staging.join("domain.cfg");
    let installer_config = staging.join("installer.cfg");

    fs::write(
        &persistent_config,
        domain_config(&name, memory, vcpus, &disk, None),
    )?;

    fs::write(
        &installer_config,
        domain_config(&name, memory, vcpus, &disk, Some(&iso)),
    )?;

    println!("Allocating virtual disk...");

    runner.checked(
        "sudo",
        &[
            "qemu-img",
            "create",
            "-f",
            "qcow2",
            &disk,
            &format!("{capacity}G"),
        ],
    )?;

    println!("Installing persistent configuration...");

    runner.checked(
        "sudo",
        &[
            "install",
            "-o",
            "root",
            "-g",
            "root",
            "-m",
            "0644",
            persistent_config.to_str().unwrap(),
            &config,
        ],
    )?;

    println!("Launching Kali installer...");

    runner.checked(
        "sudo",
        &[
            "xl",
            "create",
            installer_config.to_str().unwrap(),
        ],
    )?;

    println!("\nInstallation domain created.");

    println!("{}", runner.checked("sudo", &["xl", "list"])?);

    println!("Connect to the installer using:");
    println!("  sudo xl vncviewer {name}");

    println!("\nSelect Europe/Helsinki in the installer.");
    println!("The installation domain stops on reboot.");
    println!("Start the installed machine from Manage machines.");

    Ok(())
}
