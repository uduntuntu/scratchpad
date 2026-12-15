use std::io::{self, Read};

pub struct Random<R>(pub R);

impl<R: Read> Random<R> {
    // Rejection sampling retains an exact uniform distribution, including
    // ranges whose sizes do not divide 2^128.
    pub fn below(&mut self, bound: u128) -> io::Result<u128> {
        if bound == 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "empty random range",
            ));
        }
        let threshold = bound.wrapping_neg() % bound;
        loop {
            let mut bytes = [0; 16];
            self.0.read_exact(&mut bytes)?;
            let draw = u128::from_le_bytes(bytes);
            if draw >= threshold {
                return Ok(draw % bound);
            }
        }
    }

    pub fn byte(&mut self, alphabet: &[u8]) -> io::Result<u8> {
        Ok(alphabet[self.below(alphabet.len() as u128)? as usize])
    }
}
