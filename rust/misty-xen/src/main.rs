mod catalog;
mod command;
mod distribution;
mod installation;
mod xen;

use command::CommandRunner;
use std::io::{self, Write};

fn prompt(message: &str) -> io::Result<String> {
    print!("{message}");
    io::stdout().flush()?;

    let mut input = String::new();

    if io::stdin().read_line(&mut input)? == 0 {
        return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "Input closed"));
    }

    Ok(input.trim().to_owned())
}

fn confirm(message: &str) -> io::Result<bool> {
    Ok(prompt(message)? == "yes")
}

fn manage_domains(runner: &CommandRunner) -> io::Result<()> {
    loop {
        let domains = catalog::discover(runner)?;

        println!("\n=== Domain catalogue ===\n");
        catalog::display(&domains);

        println!("\n[R] Refresh");
        println!("[B] Back");

        let selection = prompt("\nSelect domain: ")?;

        match selection.to_lowercase().as_str() {
            "b" => return Ok(()),
            "r" => continue,
            _ => {}
        }

        let Some(domain) = selection
            .parse::<usize>()
            .ok()
            .and_then(|v| v.checked_sub(1))
            .and_then(|v| domains.get(v))
        else {
            println!("Invalid selection");
            continue;
        };

        println!("\n=== {} ===", domain.name);

        if let Some(config) = &domain.config {
            println!("Configuration: {}", config.display());
        }

        if domain.id == Some(0) {
            println!("Control domain: read-only");
            continue;
        }

        if domain.running() {
            println!("[S] Shutdown");
            println!("[R] Reboot");
            println!("[D] Force stop");
        } else {
            println!("[S] Start");
        }

        println!("[B] Back");

        let action = prompt("\nAction: ")?.to_lowercase();

        let result = match (domain.running(), action.as_str()) {
            (false, "s") => xen::start(runner, domain),
            (true, "s") => xen::shutdown(runner, domain),
            (true, "r") => xen::reboot(runner, domain),

            (true, "d") => {
                let message = format!("Force stop {}? Type yes: ", domain.name);

                if confirm(&message)? {
                    xen::destroy(runner, domain)
                } else {
                    Ok(())
                }
            }

            (_, "b") => continue,

            _ => {
                println!("Invalid action");
                continue;
            }
        };

        match result {
            Ok(()) => println!("Operation completed"),
            Err(error) => eprintln!("{error}"),
        }
    }
}

fn manage_services(runner: &CommandRunner) -> io::Result<()> {
    loop {
        println!("\n=== Xen services ===");
        println!("Status: {}", xen::service_status(runner)?);

        println!("\n[1] Start Xen services");
        println!("[2] Stop Xen services");
        println!("[B] Back");

        let result = match prompt("\nSelection: ")?.to_lowercase().as_str() {
            "1" => xen::start_services(runner),

            "2" => {
                if confirm("Stop Xen services and guests? Type yes: ")? {
                    xen::stop_services(runner)
                } else {
                    Ok(())
                }
            }

            "b" => return Ok(()),

            _ => {
                println!("Invalid selection");
                continue;
            }
        };

        if let Err(error) = result {
            eprintln!("{error}");
        }
    }
}

fn main() -> io::Result<()> {
    let runner = CommandRunner::new()?;

    loop {
        println!("\n╔════════════════════════════════╗");
        println!("║           misty-xen            ║");
        println!("╚════════════════════════════════╝");

        println!("\nXen services: {}", xen::service_status(&runner)?);

        println!("\n[1] Manage machines");
        println!("[2] Create Kali HVM");
        println!("[3] Acquire and verify Kali installation image");
        println!("[4] Manage networks (TODO)");
        println!("[5] Manage Xen services");
        println!("[Q] Quit");

        let result = match prompt("\nSelection: ")?.to_lowercase().as_str() {
            "1" => manage_domains(&runner),
            "2" => installation::create_kali(&runner),
            "3" => distribution::kali_weekly(&runner).map(|_| ()),
            "5" => manage_services(&runner),

            "4" => {
                println!("Not implemented");
                Ok(())
            }

            "q" => return Ok(()),

            _ => {
                println!("Invalid selection");
                Ok(())
            }
        };

        if let Err(error) = result {
            eprintln!("{error}");
        }
    }
}
