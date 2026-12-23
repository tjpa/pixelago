//! Words that change with a number, each form written whole ("1 model", "3 models"; "is", "are"), never made by
//! adding an "s": a translation gives its own forms for each, and some languages have more than two, so the choice
//! between them is made here, in one place, rather than in every sentence.

/// The form of a word for `n`: `one` for exactly one, `many` for any other number (none too).
pub fn plural<'a>(n: usize, one: &'a str, many: &'a str) -> &'a str {
    if n == 1 { one } else { many }
}

/// `n` and the form of its noun for it: "1 model", "0 models", "3 models".
pub fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", plural(n, one, many))
}

/// An image's size: "1024 × 768".
pub fn pixels([w, h]: [u32; 2]) -> String {
    format!("{w} × {h}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_takes_the_singular_and_any_other_number_the_plural() {
        assert_eq!(count(1, "model", "models"), "1 model");
        assert_eq!(count(0, "model", "models"), "0 models");
        assert_eq!(count(3, "model file is", "model files are"), "3 model files are");
        assert_eq!(plural(1, "is", "are"), "is");
    }
}
