pub mod random;
pub mod wordlist;

use random::Random;
use std::io::Read;
use wordlist::Wordlist;

pub const SPECIAL: &[u8] = b"!#%&/-.,;:_*";
pub const SEPARATORS: &[u8] = b"0123456789!#%&/-.,;:_*";
const UPPER: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ";
const DIGITS: &[u8] = b"0123456789";
const UPPER_OR_DIGIT: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
const SUFFIX_LEN: usize = 3;
const MAX_WORDS: usize = 6;
pub const DEFAULT_MAX: u8 = 52;
pub const DEFAULT_MIN: usize = 35;

// A prefix sum of the number of ordered word tuples for each total
// letter count. Separators and suffix are budgeted separately.
struct Completions {
    prefix: Vec<Vec<u128>>,
}

impl Completions {
    fn new(words: &Wordlist<'_>, max: usize) -> Result<Self, String> {
        let mut exact = vec![vec![0u128; max + 1]; MAX_WORDS + 1];
        exact[0][0] = 1;
        for n in 1..=MAX_WORDS {
            for letters in 1..=max {
                for (len, bucket) in words.buckets.iter().enumerate().take(letters + 1).skip(1) {
                    let add = exact[n - 1][letters - len]
                        .checked_mul(bucket.len() as u128)
                        .ok_or("word tuple count overflow")?;
                    exact[n][letters] = exact[n][letters]
                        .checked_add(add)
                        .ok_or("word tuple count overflow")?;
                }
            }
        }
        for row in &mut exact {
            for i in 1..row.len() {
                row[i] = row[i]
                    .checked_add(row[i - 1])
                    .ok_or("word tuple count overflow")?;
            }
        }
        Ok(Self { prefix: exact })
    }

    // Inclusive range; each tuple is counted once, with replacement.
    fn count(&self, n: usize, min: usize, max: usize) -> u128 {
        if min > max {
            return 0;
        }
        let row = &self.prefix[n];
        row[max] - if min == 0 { 0 } else { row[min - 1] }
    }
}

struct Recipe {
    count: usize,
    min_letters: usize,
    max_letters: usize,
    tuples: u128,
}

pub struct Generator<'a> {
    words: &'a Wordlist<'a>,
    completions: Completions,
    recipes: Vec<Recipe>,
}

#[derive(Debug)]
pub struct Passphrase {
    pub value: String,
    pub character_bits: f64,
    pub recipe_bits: f64,
}

impl<'a> Generator<'a> {
    pub fn new(words: &'a Wordlist<'a>, english: bool, max: u8) -> Result<Self, String> {
        let max = usize::from(max);
        if max <= SUFFIX_LEN {
            return Err("maximum length cannot fit a word and the suffix".into());
        }
        let completions = Completions::new(words, max)?;
        // An explicit cap below the normal minimum requests that exact
        // length. Fall back to the largest attainable shorter length only
        // if no valid phrase of the requested length exists.
        let mut min = DEFAULT_MIN.min(max);
        let mut upper = max;
        let preferred: &[usize] = if english { &[4, 5, 6] } else { &[3] };
        let recipes = loop {
            let make_recipe = |count: usize| {
                let overhead = SUFFIX_LEN + count - 1;
                let max_letters = upper.checked_sub(overhead)?;
                let min_letters = min.saturating_sub(overhead);
                let tuples = completions.count(count, min_letters, max_letters);
                (tuples != 0).then_some(Recipe {
                    count,
                    min_letters,
                    max_letters,
                    tuples,
                })
            };
            let preferred: Vec<_> = preferred.iter().filter_map(|&n| make_recipe(n)).collect();
            if !preferred.is_empty() {
                break preferred;
            }
            // Only a short explicit cap may reduce the normal word count.
            if max < DEFAULT_MIN {
                if let Some(shorter) = (1..if english { 4 } else { 3 }).rev().find_map(make_recipe)
                {
                    break vec![shorter];
                }
                if upper > SUFFIX_LEN + 1 {
                    upper -= 1;
                    min = upper;
                    continue;
                }
            }
            return Err("no word sequence fits the requested length".into());
        };
        Ok(Self {
            words,
            completions,
            recipes,
        })
    }

    // Worst-case min-entropy of the entire configured recipe, not an
    // estimate that treats the length-conditioned words as independent.
    // The most probable suffix has an uppercase second byte (then ten
    // possible final digits). Word count is drawn uniformly first.
    pub fn recipe_bits(&self) -> f64 {
        let suffix_bits = ((SPECIAL.len() * UPPER_OR_DIGIT.len() * DIGITS.len()) as f64).log2();
        let tuple_bits = self
            .recipes
            .iter()
            .map(|r| {
                (r.tuples as f64).log2() + (r.count - 1) as f64 * (SEPARATORS.len() as f64).log2()
            })
            .fold(f64::INFINITY, f64::min);
        (self.recipes.len() as f64).log2() + tuple_bits + suffix_bits
    }

    pub fn generate<R: Read>(&self, random: &mut Random<R>) -> Result<Passphrase, String> {
        // Draw the suffix first, as required by the recipe.
        let special = random.byte(SPECIAL).map_err(random_error)?;
        let second = random.byte(UPPER_OR_DIGIT).map_err(random_error)?;
        let third = random
            .byte(if second.is_ascii_uppercase() {
                DIGITS
            } else {
                UPPER
            })
            .map_err(random_error)?;
        let recipe = &self.recipes[random
            .below(self.recipes.len() as u128)
            .map_err(random_error)? as usize];
        let mut min = recipe.min_letters;
        let mut max = recipe.max_letters;
        let mut value = String::new();
        for left in (1..=recipe.count).rev() {
            // Each candidate word has a weight equal to its remaining
            // valid completions. A single uniform draw selects a word,
            // not a length bucket uniformly. Thus every full word tuple
            // satisfying the inclusive budget is equiprobable.
            let mut draw = random
                .below(self.completions.count(left, min, max))
                .map_err(random_error)?;
            let mut selected = None;
            for (len, bucket) in self.words.buckets.iter().enumerate().take(max + 1).skip(1) {
                if bucket.is_empty() {
                    continue;
                }
                let completions =
                    self.completions
                        .count(left - 1, min.saturating_sub(len), max - len);
                let weight = completions * bucket.len() as u128;
                if draw < weight {
                    selected = Some(bucket[(draw / completions) as usize]);
                    break;
                }
                draw -= weight;
            }
            let word = selected.ok_or("inconsistent word tuple count")?;
            value.push_str(word);
            min = min.saturating_sub(word.len());
            max -= word.len();
            if left > 1 {
                value.push(char::from(random.byte(SEPARATORS).map_err(random_error)?));
            }
        }
        value.extend([special, second, third].map(char::from));
        let character_bits =
            value.len() as f64 * ((52 + DIGITS.len() + SPECIAL.len()) as f64).log2();
        Ok(Passphrase {
            value,
            character_bits,
            recipe_bits: self.recipe_bits(),
        })
    }
}

fn random_error(error: std::io::Error) -> String {
    format!("random source: {error}")
}
