use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    os::unix::fs::DirBuilderExt,
    path::PathBuf,
    process::{Command, Output},
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

static SEQUENCE: AtomicU64 = AtomicU64::new(0);

pub struct CommandRunner {
    log_dir: PathBuf,
}

impl CommandRunner {
    pub fn new() -> io::Result<Self> {
        let log_dir = PathBuf::from(".sensitive/logs");

        for directory in [
            PathBuf::from(".sensitive"),
            log_dir.clone(),
            log_dir.join("stdout"),
            log_dir.join("stderr"),
        ] {
            fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(directory)?;
        }

        Ok(Self { log_dir })
    }

    pub fn run(&self, program: &str, args: &[&str]) -> io::Result<Output> {
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(io::Error::other)?
            .as_nanos();

        let sequence = SEQUENCE.fetch_add(1, Ordering::Relaxed);

        let filename = format!(
            "{}-{}-{:04}-{}.log",
            timestamp,
            std::process::id(),
            sequence,
            program.replace('/', "_")
        );

        let output = Command::new(program).args(args).output()?;

        fs::write(self.log_dir.join("stdout").join(&filename), &output.stdout)?;

        fs::write(self.log_dir.join("stderr").join(&filename), &output.stderr)?;

        let mut metadata = OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.log_dir.join("commands.log"))?;

        writeln!(
            metadata,
            "{}\t{:?}\t{:?}\t{}",
            filename, program, args, output.status
        )?;

        Ok(output)
    }

    pub fn checked(&self, program: &str, args: &[&str]) -> io::Result<String> {
        let output = self.run(program, args)?;

        if !output.status.success() {
            return Err(io::Error::other(format!(
                "{}: {}",
                program,
                String::from_utf8_lossy(&output.stderr).trim()
            )));
        }

        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    }
}
