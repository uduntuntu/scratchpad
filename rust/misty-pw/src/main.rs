use misty_pw::{DEFAULT_MAX, Generator, random::Random, wordlist::Wordlist};
use std::io::{self, Write};

const HELP: &str = "Usage: misty-pw [-e|--english] [-m|--max-length <u8>] [-c|--count [<u8>]]\n\
    Default: one Finnish passphrase, 35–52 characters.\n\
    -c without a value generates 35; explicit count must be 1–100.\n\
    Strength summary: minimum nominal character-space bits and\n\
    worst-case recipe min-entropy bits per generated passphrase.";

#[derive(Default)]
struct Options {
    english: bool,
    max: Option<u8>,
    count: Option<u8>,
}

fn number(name: &str, value: &str) -> Result<u8, String> {
    value
        .parse()
        .map_err(|_| format!("{name}: expected an unsigned 8-bit integer, got {value:?}"))
}

fn parse() -> Result<Option<Options>, String> {
    let mut options = Options::default();
    let mut args = std::env::args_os().skip(1).peekable();
    while let Some(arg) = args.next() {
        let arg = arg.into_string().map_err(|_| "argument is not UTF-8")?;
        let (flag, inline) = arg
            .split_once('=')
            .map_or((arg.as_str(), None), |(a, b)| (a, Some(b)));
        match flag {
            "-h" | "--help" if inline.is_none() => return Ok(None),
            "-e" | "--english" if inline.is_none() && !options.english => options.english = true,
            "-m" | "--max-length" if options.max.is_none() => {
                let value = match inline {
                    Some(v) => v.to_owned(),
                    None => args
                        .next()
                        .ok_or("missing maximum length")?
                        .into_string()
                        .map_err(|_| "maximum length is not UTF-8")?,
                };
                options.max = Some(number("maximum length", &value)?);
            }
            "-c" | "--count" if options.count.is_none() => {
                let value = match inline {
                    Some(v) => Some(v.to_owned()),
                    None if args
                        .peek()
                        .is_some_and(|s| !s.to_string_lossy().starts_with('-')) =>
                    {
                        Some(
                            args.next()
                                .unwrap()
                                .into_string()
                                .map_err(|_| "count is not UTF-8")?,
                        )
                    }
                    None => None,
                };
                let count = value.map_or(Ok(35), |v| number("count", &v))?;
                if !(1..=100).contains(&count) {
                    return Err("count must be in 1–100".into());
                }
                options.count = Some(count);
            }
            _ => return Err(format!("unknown or repeated option: {arg}")),
        }
    }
    Ok(Some(options))
}

fn run() -> Result<(), String> {
    let Some(options) = parse()? else {
        println!("{HELP}");
        return Ok(());
    };
    let words = Wordlist::embedded(options.english)?;
    let generator = Generator::new(&words, options.english, options.max.unwrap_or(DEFAULT_MAX))?;
    let mut random =
        Random(std::fs::File::open("/dev/random").map_err(|e| format!("/dev/random: {e}"))?);
    let mut out = io::BufWriter::new(io::stdout().lock());
    let mut character_bits = f64::INFINITY;
    let mut recipe_bits = f64::INFINITY;
    for _ in 0..options.count.unwrap_or(1) {
        let phrase = generator.generate(&mut random)?;
        character_bits = character_bits.min(phrase.character_bits);
        recipe_bits = recipe_bits.min(phrase.recipe_bits);
        writeln!(out, "{}", phrase.value).map_err(|e| e.to_string())?;
    }
    // Round down rather than overstate the strength.
    writeln!(
        out,
        "Strength (minimum per passphrase): character-space {:.0} bits; recipe-aware {:.0} bits",
        character_bits.floor(),
        recipe_bits.floor()
    )
    .map_err(|e| e.to_string())?;
    out.flush().map_err(|e| e.to_string())?;
    Ok(())
}

fn main() -> std::process::ExitCode {
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("misty-pw: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}
