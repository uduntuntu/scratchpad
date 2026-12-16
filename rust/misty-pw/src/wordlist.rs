use sha3::{Digest, Sha3_512};

const FI_BYTES: &[u8] = include_bytes!("../wordlists/fi.txt");
const EN_BYTES: &[u8] = include_bytes!("../wordlists/en.txt");
pub const FI_HASH: &str = "bd06a8e95a9bab9f93b54a1188c5d071f70f4a2a9fedf2cf783926187ec6a072b66fc41f5a42ad864f13ce3f1140088cd0df922e024fa6721a329b6dc9618075";
pub const EN_HASH: &str = "252e8cb74e47673787f0e215f6787ec5d52b76cfa948043e967e48d5e3c6821e40183ef791d02ad12611413e2223a934aa2dad5ef3eeb5e84261aa593bb16835";

pub struct Wordlist<'a> {
    pub(crate) buckets: Vec<Vec<&'a str>>,
}

impl<'a> Wordlist<'a> {
    pub fn verify(bytes: &'a [u8], expected: &str) -> Result<Self, String> {
        if format!("{:x}", Sha3_512::digest(bytes)) != expected {
            return Err("SHA3-512 wordlist fingerprint mismatch".into());
        }
        let text = std::str::from_utf8(bytes).map_err(|_| "wordlist is not UTF-8")?;
        if !text.ends_with('\n') {
            return Err("wordlist lacks its final newline".into());
        }
        let mut buckets = vec![Vec::new(); 256];
        let mut previous = "";
        for word in text.lines() {
            if word.is_empty()
                || word.len() > u8::MAX as usize
                || !word.bytes().all(|b| b.is_ascii_lowercase())
                || word <= previous
            {
                return Err("wordlist must contain sorted unique ASCII lowercase words".into());
            }
            buckets[word.len()].push(word);
            previous = word;
        }
        if previous.is_empty() {
            return Err("empty wordlist".into());
        }
        Ok(Self { buckets })
    }

    pub fn embedded(english: bool) -> Result<Wordlist<'static>, String> {
        // Check both embedded resources even if only one is selected.
        let fi = Wordlist::verify(FI_BYTES, FI_HASH).map_err(|e| format!("Finnish: {e}"))?;
        let en = Wordlist::verify(EN_BYTES, EN_HASH).map_err(|e| format!("English: {e}"))?;
        Ok(if english { en } else { fi })
    }

    pub fn len(&self) -> usize {
        self.buckets.iter().map(Vec::len).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}
