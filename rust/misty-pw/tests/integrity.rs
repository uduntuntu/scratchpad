use misty_pw::{
    Generator, SEPARATORS, SPECIAL,
    random::Random,
    wordlist::{EN_HASH, FI_HASH, Wordlist},
};
use sha3::{Digest, Sha3_512};

fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha3_512::digest(bytes))
}

#[test]
fn independent_digest_manifest_and_embedded_constants_agree() {
    let manifest = include_str!("../WORDLISTS.sha3-512");
    let mut lines = manifest.lines();
    for (bytes, constant, path, count) in [
        (
            include_bytes!("../wordlists/fi.txt").as_slice(),
            FI_HASH,
            "wordlists/fi.txt",
            76_520,
        ),
        (
            include_bytes!("../wordlists/en.txt").as_slice(),
            EN_HASH,
            "wordlists/en.txt",
            77_568,
        ),
    ] {
        let computed = hash(bytes);
        assert_eq!(computed, constant);
        assert_eq!(lines.next().unwrap(), format!("{computed}  {path}"));
        let list = Wordlist::verify(bytes, constant).unwrap();
        assert_eq!(list.len(), count);
    }
    assert!(lines.next().is_none());
}

#[test]
fn changed_wordlist_and_bad_structure_are_rejected() {
    let mut modified = include_bytes!("../wordlists/fi.txt").to_vec();
    modified[0] = b'z';
    assert!(Wordlist::verify(&modified, FI_HASH).is_err());
    for bytes in [
        b"a\na\n".as_slice(),
        b"b\na\n",
        b"a-b\n",
        b"a\nB\n",
        b"a",
        b"\n",
    ] {
        assert!(Wordlist::verify(bytes, &hash(bytes)).is_err());
    }
}

#[test]
fn unbiased_rejection_and_eof() {
    let stream = [0u128.to_le_bytes(), 7u128.to_le_bytes()].concat();
    let mut random = Random(stream.as_slice());
    assert_eq!(random.below(10).unwrap(), 7); // zero is rejected, 7 accepted
    assert!(random.below(10).is_err());
    assert!(random.below(0).is_err());
}

#[test]
fn toy_recipe_matches_exhaustive_enumeration() {
    let bytes = b"a\nbb\nccc\n";
    let list = Wordlist::verify(bytes, &hash(bytes)).unwrap();
    // 9 bytes: suffix 3, 2 separators, 4 lowercase letters.
    // Exactly three ordered tuples: (a,a,bb), (a,bb,a), (bb,a,a).
    let generator = Generator::new(&list, false, 9).unwrap();
    let expected = (3 * SEPARATORS.len().pow(2) * SPECIAL.len() * 36 * 10) as f64;
    assert!((generator.recipe_bits() - expected.log2()).abs() < 1e-10);
    // Enumerate random choice of the ordered tuple. Draws are all >=
    // rejection threshold; choose first word via the first weighted draw.
    let mut observed = std::collections::BTreeSet::new();
    for first in 300..303u128 {
        for second in 300..302u128 {
            // suffix draws, recipe draw, word, separator, word, separator, word
            let draws = [300, 300, 300, 300, first, 300, second, 300, 300];
            let bytes: Vec<_> = draws.into_iter().flat_map(u128::to_le_bytes).collect();
            let phrase = generator.generate(&mut Random(bytes.as_slice())).unwrap();
            assert_eq!(phrase.value.len(), 9);
            let stem = &phrase.value[..6];
            let words: Vec<_> = stem.split(|c: char| !c.is_ascii_lowercase()).collect();
            observed.insert(words.join(" "));
        }
    }
    assert_eq!(
        observed,
        ["a a bb", "a bb a", "bb a a"]
            .into_iter()
            .map(String::from)
            .collect()
    );
}

#[test]
fn suffix_draws_first_and_uses_both_class_orders() {
    let bytes = b"a\nbb\nccc\n";
    let list = Wordlist::verify(bytes, &hash(bytes)).unwrap();
    let generator = Generator::new(&list, false, 9).unwrap();
    for (second, expected) in [(360u128, b"!A0".as_slice()), (386u128, b"!0W".as_slice())] {
        let draws = [360, second, 360, 300, 300, 300, 300, 300, 300];
        let bytes: Vec<_> = draws.into_iter().flat_map(u128::to_le_bytes).collect();
        let phrase = generator.generate(&mut Random(bytes.as_slice())).unwrap();
        assert_eq!(&phrase.value.as_bytes()[6..], expected);
    }
}
