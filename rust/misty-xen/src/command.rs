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

pub struct LoggedOutput {
    pub output: Output,
    pub stdout_path: PathBuf,
    pub stderr_path: PathBuf,
}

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

    fn execute(&self, program: &str, args: &[&str]) -> io::Result<LoggedOutput> {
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

        let stdout_path = self.log_dir.join("stdout").join(&filename);

        let stderr_path = self.log_dir.join("stderr").join(&filename);

        let output = Command::new(program).args(args).output()?;

        fs::write(&stdout_path, &output.stdout)?;
        fs::write(&stderr_path, &output.stderr)?;

        let mut metadata = OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.log_dir.join("commands.log"))?;

        writeln!(
            metadata,
            "{}\t{:?}\t{:?}\t{}",
            filename, program, args, output.status
        )?;

        Ok(LoggedOutput {
            output,
            stdout_path,
            stderr_path,
        })
    }

    pub fn run(&self, program: &str, args: &[&str]) -> io::Result<Output> {
        Ok(self.execute(program, args)?.output)
    }

    pub fn run_logged(&self, program: &str, args: &[&str]) -> io::Result<LoggedOutput> {
        let result = self.execute(program, args)?;

        if !result.output.status.success() {
            return Err(io::Error::other(format!(
                "{}: {}\nDiagnostics: {}",
                program,
                String::from_utf8_lossy(&result.output.stderr).trim(),
                result.stderr_path.display()
            )));
        }

        Ok(result)
    }

    pub fn checked(&self, program: &str, args: &[&str]) -> io::Result<String> {
        let result = self.run_logged(program, args)?;

        Ok(String::from_utf8_lossy(&result.output.stdout).into_owned())
    }
}
