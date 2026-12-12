use crate::{catalog::Domain, command::CommandRunner};

use std::io;

pub fn service_status(runner: &CommandRunner) -> io::Result<String> {
    let output = runner.run("systemctl", &["is-active", "xen.service"])?;

    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

pub fn start_services(runner: &CommandRunner) -> io::Result<()> {
    runner.checked("sudo", &["systemctl", "start", "xen.service"])?;

    Ok(())
}

pub fn stop_services(runner: &CommandRunner) -> io::Result<()> {
    runner.checked("sudo", &["systemctl", "stop", "xen.service"])?;

    Ok(())
}

pub fn start(runner: &CommandRunner, domain: &Domain) -> io::Result<()> {
    if domain.running() {
        return Err(io::Error::other("Domain already running"));
    }

    let config = domain
        .config
        .as_ref()
        .ok_or_else(|| io::Error::other("No configuration found"))?;

    let config = config
        .to_str()
        .ok_or_else(|| io::Error::other("Invalid configuration path"))?;

    runner.checked("sudo", &["xl", "create", config])?;

    Ok(())
}

fn guest_id(domain: &Domain) -> io::Result<String> {
    match domain.id {
        Some(0) => Err(io::Error::other("Operation prohibited on Domain-0")),
        Some(id) => Ok(id.to_string()),
        None => Err(io::Error::other("Domain is not running")),
    }
}

pub fn shutdown(runner: &CommandRunner, domain: &Domain) -> io::Result<()> {
    let id = guest_id(domain)?;

    runner.checked("sudo", &["xl", "shutdown", &id])?;

    Ok(())
}

pub fn reboot(runner: &CommandRunner, domain: &Domain) -> io::Result<()> {
    let id = guest_id(domain)?;

    runner.checked("sudo", &["xl", "reboot", &id])?;

    Ok(())
}

pub fn destroy(runner: &CommandRunner, domain: &Domain) -> io::Result<()> {
    let id = guest_id(domain)?;

    runner.checked("sudo", &["xl", "destroy", &id])?;

    Ok(())
}
