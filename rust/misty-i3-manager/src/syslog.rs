use std::process::Command;

pub fn write(priority: &str, message: &str) {
    match Command::new("logger")
        .args(["--tag", "misty-i3-manager", "--priority", priority, "--"])
        .arg(message)
        .status()
    {
        Ok(status) if status.success() => (),
        Ok(status) => {
            eprintln!("misty-i3-manager: syslog failed: {status}");
        }
        Err(error) => {
            eprintln!("misty-i3-manager: syslog failed: {error}");
        }
    }
}
