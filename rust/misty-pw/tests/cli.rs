use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_misty-pw");
const SPECIAL: &[u8] = b"!#%&/-.,;:_*";
const SEP: &[u8] = b"0123456789!#%&/-.,;:_*";

fn check(args: &[&str], english: bool, count: usize, min: usize, max: usize) {
    let result = Command::new(BIN).args(args).output().unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(result.stderr.is_empty());
    let stdout = std::str::from_utf8(&result.stdout).unwrap();
    let lines: Vec<_> = stdout.lines().collect();
    assert_eq!(lines.len(), count + 1);
    let list = if english {
        include_str!("../wordlists/en.txt")
    } else {
        include_str!("../wordlists/fi.txt")
    };
    let dictionary: Vec<_> = list.lines().collect();
    let mut shortest = usize::MAX;
    for phrase in &lines[..count] {
        assert!(phrase.is_ascii());
        assert!((min..=max).contains(&phrase.len()));
        shortest = shortest.min(phrase.len());
        let suffix = &phrase.as_bytes()[phrase.len() - 3..];
        assert!(SPECIAL.contains(&suffix[0]));
        assert!(
            suffix[1].is_ascii_uppercase() && suffix[2].is_ascii_digit()
                || suffix[1].is_ascii_digit() && suffix[2].is_ascii_uppercase()
        );
        let stem = &phrase[..phrase.len() - 3];
        assert!(
            stem.bytes()
                .all(|b| b.is_ascii_lowercase() || SEP.contains(&b))
        );
        let words: Vec<_> = stem.split(|c: char| !c.is_ascii_lowercase()).collect();
        if min >= 35 {
            assert!(if english {
                (4..=6).contains(&words.len())
            } else {
                words.len() == 3
            });
        }
        assert!(words.iter().all(|w| dictionary.binary_search(w).is_ok()));
    }
    let summary = lines[count];
    let expected_character_bits = (shortest as f64 * 74f64.log2()).floor() as u32;
    let prefix = format!(
        "Strength (minimum per passphrase): character-space {expected_character_bits} bits; recipe-aware "
    );
    let bits = summary
        .strip_prefix(&prefix)
        .unwrap()
        .strip_suffix(" bits")
        .unwrap()
        .parse::<u32>()
        .unwrap();
    assert!(bits > 0 && bits <= expected_character_bits);
}

#[test]
fn default_finnish_and_english() {
    check(&[], false, 1, 35, 52);
    check(&["-e"], true, 1, 35, 52);
}

#[test]
fn all_count_forms_and_maximum() {
    check(&["-c"], false, 35, 35, 52);
    check(&["--english", "--count"], true, 35, 35, 52);
    check(&["-c", "100"], false, 100, 35, 52);
    check(&["--count=2", "--english"], true, 2, 35, 52);
}

#[test]
fn length_caps_and_both_cli_spellings() {
    check(&["-m", "35", "-c", "3"], false, 3, 35, 35);
    check(
        &["--max-length=35", "--english", "--count=3"],
        true,
        3,
        35,
        35,
    );
    check(&["-e", "-m", "12", "-c", "3"], true, 3, 12, 12);
    check(&["-m", "8", "-c", "3"], false, 3, 8, 8);
    check(&["-e", "-m", "4"], true, 1, 4, 4);
    check(&["-m", "255", "-c", "2"], false, 2, 35, 255);
    check(&["-e", "-m", "255", "-c", "2"], true, 2, 35, 255);
}

#[test]
fn malformed_options_fail_with_stderr_only() {
    for args in [
        vec!["-m"],
        vec!["-m", "0"],
        vec!["-m", "3"],
        vec!["-m", "256"],
        vec!["-m", "-1"],
        vec!["-c", "0"],
        vec!["-c", "101"],
        vec!["-c", "256"],
        vec!["-c", "abc"],
        vec!["--count="],
        vec!["--unknown"],
        vec!["-e", "-e"],
    ] {
        let result = Command::new(BIN).args(&args).output().unwrap();
        assert!(!result.status.success(), "{args:?}");
        assert!(result.stdout.is_empty(), "{args:?}");
        assert!(!result.stderr.is_empty(), "{args:?}");
    }
}
