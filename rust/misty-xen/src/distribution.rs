use crate::command::CommandRunner;

use std::{
    fs, io,
    path::{Path, PathBuf},
};

const KALI_DIR: &str = "/media/installation/kali";
const KALI_URL: &str = "https://cdimage.kali.org/kali-weekly";

const KALI_SIGNER: &str = "827C8569F2518CC677FECA1AED65462EC8D5E4C5";

fn path_str(path: &Path) -> io::Result<&str> {
    path.to_str()
        .ok_or_else(|| io::Error::other("Invalid path"))
}

pub fn kali_weekly(runner: &CommandRunner) -> io::Result<PathBuf> {
    let week = runner.checked("date", &["+%G-W%V"])?.trim().to_owned();

    let directory = PathBuf::from(KALI_DIR);
    fs::create_dir_all(&directory)?;

    let filename = format!("kali-linux-{week}-installer-netinst-amd64.iso");

    let iso = directory.join(&filename);
    let partial = directory.join(format!("{filename}.part"));

    println!("Kali weekly release: {week}");

    println!("Retrieving checksum manifest...");

    let manifest = runner.run_logged("wget", &["-qO-", &format!("{KALI_URL}/SHA256SUMS")])?;

    println!("Retrieving detached signature...");

    let signature = runner.run_logged("wget", &["-qO-", &format!("{KALI_URL}/SHA256SUMS.gpg")])?;

    println!("Authenticating checksum manifest...");

    runner.checked(
        "gpg",
        &[
            "--batch",
            "--assert-signer",
            KALI_SIGNER,
            "--verify",
            path_str(&signature.stdout_path)?,
            path_str(&manifest.stdout_path)?,
        ],
    )?;

    let checksums = String::from_utf8(manifest.output.stdout).map_err(io::Error::other)?;

    let expected = checksums
        .lines()
        .find_map(|line| {
            let (hash, name) = line.split_once(char::is_whitespace)?;

            let name = name.trim_start().trim_start_matches('*');

            if name == filename && hash.len() == 64 && hash.bytes().all(|c| c.is_ascii_hexdigit()) {
                Some(hash.to_ascii_lowercase())
            } else {
                None
            }
        })
        .ok_or_else(|| {
            io::Error::other(format!(
                "Image absent from authenticated manifest: {filename}"
            ))
        })?;

    if iso.exists() {
        println!("Using existing installation image...");
        verify_checksum(runner, &iso, &expected)?;
    } else {
        println!("Downloading installation image...");

        runner.checked(
            "wget",
            &["-O", path_str(&partial)?, &format!("{KALI_URL}/{filename}")],
        )?;

        verify_checksum(runner, &partial, &expected)?;

        fs::rename(&partial, &iso)?;
    }

    println!("Installation image verified.");
    println!("{}", iso.display());

    Ok(iso)
}

fn verify_checksum(runner: &CommandRunner, path: &Path, expected: &str) -> io::Result<()> {
    println!("Verifying SHA-256 checksum...");

    let output = runner.checked("sha256sum", &[path_str(path)?])?;

    let actual = output
        .split_whitespace()
        .next()
        .ok_or_else(|| io::Error::other("Missing calculated checksum"))?;

    if actual != expected {
        return Err(io::Error::other(format!(
            "Checksum mismatch: {}\nExpected: {}\nActual:   {}",
            path.display(),
            expected,
            actual
        )));
    }

    println!("SHA-256: {actual}");

    Ok(())
}
