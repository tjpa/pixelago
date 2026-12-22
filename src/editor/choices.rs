//! Choices in a text: `{red|green|blue}` is one of them, picked when a run is sent.
//!
//! - `{a|b|c}`: one option, each as likely.
//! - `{3::a|b}`: weights before `::` (a number; an option without one weighs 1): `a` three times as often as `b`.
//! - `{2$$a|b|c}`: two different options, joined by ", "; `{1-3$$a|b|c}` one to three of them.
//! - Options may hold choices of their own: `{a {small|big} dog|a cat}`.
//! - `\{`, `\}`, `\|` and `\\` are the characters themselves.
//!
//! Braces with no `|` at their top (and no `$$` count) are kept as they are, so a text holding JSON or a lone
//! `{name}` is left alone; a `{` with no `}` to close it is kept too.
//!
//! The picks come from a seed: the same seed gives the same text. The workflow keeps one seed for all its texts
//! (`EGraph::choices`), each text's picks drawn from it with the node and the input mixed in (`text_seed`), so a
//! text's picks don't change when another text's do.

/// A text's parts: what stays as written, and the choices.
#[derive(Debug, PartialEq)]
enum Part {
    Lit(String),
    /// how many options to pick (at least, at most), and the options with their weights
    Group {
        min: usize,
        max: usize,
        opts: Vec<(f64, Vec<Part>)>,
    },
}

/// Whether the text holds any choice.
pub fn has_choices(s: &str) -> bool {
    s.contains('{') && parse(s).iter().any(|p| matches!(p, Part::Group { .. }))
}

/// The text with each choice replaced by its pick, the picks drawn from `seed`.
pub fn resolve(s: &str, seed: u64) -> String {
    if !s.contains('{') && !s.contains('\\') {
        return s.to_string();
    }
    let mut rng = Rng(seed);
    let mut out = String::with_capacity(s.len());
    write(&parse(s), &mut rng, &mut out);
    out
}

/// A text's own seed from the workflow's: its node and input mixed in.
pub fn text_seed(seed: u64, node: u32, input: &str) -> u64 {
    // FNV-1a over the node and the input's name, then mixed with the seed
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in node.to_le_bytes().iter().chain(input.as_bytes()) {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    Rng(seed ^ h).next()
}

fn parse(s: &str) -> Vec<Part> {
    let c: Vec<char> = s.chars().collect();
    let mut i = 0;
    seq(&c, &mut i, false)
}

/// Parts up to the end, or (inside a choice) up to the `|` or `}` that ends the option.
fn seq(c: &[char], i: &mut usize, inside: bool) -> Vec<Part> {
    let mut parts = Vec::new();
    let mut lit = String::new();
    while *i < c.len() {
        match c[*i] {
            '\\' if *i + 1 < c.len() && matches!(c[*i + 1], '{' | '}' | '|' | '\\') => {
                lit.push(c[*i + 1]);
                *i += 2;
            }
            '|' | '}' if inside => break,
            '{' => match group(c, *i) {
                Some((g, end)) => {
                    if !lit.is_empty() {
                        parts.push(Part::Lit(std::mem::take(&mut lit)));
                    }
                    parts.extend(g);
                    *i = end;
                }
                None => {
                    lit.push('{');
                    *i += 1;
                }
            },
            ch => {
                lit.push(ch);
                *i += 1;
            }
        }
    }
    if !lit.is_empty() {
        parts.push(Part::Lit(lit));
    }
    parts
}

/// The braces opening at `start`: a choice, or (no `|` and no count) the braces as written with what is inside them;
/// and where they end. None when no `}` closes them.
fn group(c: &[char], start: usize) -> Option<(Vec<Part>, usize)> {
    close(c, start)?;
    let mut i = start + 1;
    let counted = count(c, &mut i);
    let mut opts = Vec::new();
    loop {
        let w = weight(c, &mut i);
        let body = seq(c, &mut i, true);
        opts.push((w, body));
        // (`close` found the `}`, so the option ends at a `|` or at it)
        let at = c[i];
        i += 1;
        if at == '}' {
            break;
        }
    }
    if counted.is_none() && opts.len() == 1 {
        // not a choice: the braces stay, with what is inside them (weights read as text again)
        let mut j = start + 1;
        let inner = seq(c, &mut j, true);
        let mut parts = vec![Part::Lit("{".into())];
        parts.extend(inner);
        parts.push(Part::Lit("}".into()));
        return Some((parts, j + 1));
    }
    let (min, max) = counted.unwrap_or((1, 1));
    Some((vec![Part::Group { min, max, opts }], i))
}

/// Where the `}` closing the `{` at `start` is (escapes and nested braces skipped).
fn close(c: &[char], start: usize) -> Option<usize> {
    let mut depth = 0;
    let mut i = start;
    while i < c.len() {
        match c[i] {
            '\\' => i += 1,
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// A count before `$$` at `i` (`2$$`, `1-3$$`), read past when there is one.
fn count(c: &[char], i: &mut usize) -> Option<(usize, usize)> {
    let mut j = *i;
    let num = |j: &mut usize| {
        let s = *j;
        while *j < c.len() && c[*j].is_ascii_digit() {
            *j += 1;
        }
        c[s..*j].iter().collect::<String>().parse::<usize>().ok()
    };
    let lo = num(&mut j)?;
    let hi = if c.get(j) == Some(&'-') {
        j += 1;
        num(&mut j)?
    } else {
        lo
    };
    if c.get(j) == Some(&'$') && c.get(j + 1) == Some(&'$') {
        *i = j + 2;
        Some((lo.min(hi), lo.max(hi)))
    } else {
        None
    }
}

/// A weight before `::` at `i`, read past when there is one; else 1.
fn weight(c: &[char], i: &mut usize) -> f64 {
    let mut j = *i;
    while j < c.len() && (c[j].is_ascii_digit() || c[j] == '.') {
        j += 1;
    }
    if j > *i
        && c.get(j) == Some(&':')
        && c.get(j + 1) == Some(&':')
        && let Ok(w) = c[*i..j].iter().collect::<String>().parse::<f64>()
    {
        *i = j + 2;
        return w.max(0.0);
    }
    1.0
}

fn write(parts: &[Part], rng: &mut Rng, out: &mut String) {
    for p in parts {
        match p {
            Part::Lit(s) => out.push_str(s),
            Part::Group { min, max, opts } => {
                let n = (*min + (rng.next() % (max - min + 1) as u64) as usize).min(opts.len());
                // n different options, each drawn by weight from those left
                let mut left: Vec<usize> = (0..opts.len()).collect();
                for k in 0..n {
                    let total: f64 = left.iter().map(|&o| opts[o].0).sum();
                    let at = if total > 0.0 {
                        let mut r = rng.unit() * total;
                        left.iter()
                            .position(|&o| {
                                r -= opts[o].0;
                                r < 0.0
                            })
                            .unwrap_or(left.len() - 1)
                    } else {
                        (rng.next() % left.len() as u64) as usize
                    };
                    if k > 0 {
                        out.push_str(", ");
                    }
                    write(&opts[left.remove(at)].1, rng, out);
                }
            }
        }
    }
}

/// SplitMix64: small, fast, and the same everywhere.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// in [0, 1)
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn all(s: &str) -> BTreeSet<String> {
        (0..400).map(|k| resolve(s, k)).collect()
    }

    #[test]
    fn plain_text_is_kept() {
        for s in [
            "a cat",
            r#"{"a": 1, "b": [2]}"#,
            "{name}",
            "a { b",
            "}{",
            "{}",
            "50% off | sale",
        ] {
            assert_eq!(resolve(s, 7), s, "{s}");
            assert!(!has_choices(s), "{s}");
        }
    }

    #[test]
    fn a_choice_picks_one_option_by_seed() {
        let s = "a {red|green|blue} car";
        assert!(has_choices(s));
        assert_eq!(resolve(s, 3), resolve(s, 3));
        assert_eq!(
            all(s),
            ["a blue car", "a green car", "a red car"].map(String::from).into()
        );
        // an empty option is one too
        assert_eq!(all("x{|y}"), ["x", "xy"].map(String::from).into());
    }

    #[test]
    fn weights_tilt_the_picks() {
        let reds = (0..2000).filter(|k| resolve("{3::red|blue}", *k) == "red").count();
        assert!((1350..1650).contains(&reds), "{reds}");
        // a weight of 0 is never picked while another can be
        assert_eq!(all("{0::red|blue}"), ["blue"].map(String::from).into());
    }

    #[test]
    fn a_count_picks_different_options() {
        for k in 0..200 {
            let r = resolve("{2$$a|b|c}", k);
            let picked: Vec<&str> = r.split(", ").collect();
            assert_eq!(picked.len(), 2, "{r}");
            assert_ne!(picked[0], picked[1]);
        }
        let sizes: BTreeSet<usize> = (0..400)
            .map(|k| resolve("{1-3$$a|b|c}", k).split(", ").count())
            .collect();
        assert_eq!(sizes, [1, 2, 3].into());
        // more than there are: all of them
        assert_eq!(resolve("{5$$a|b}", 1).split(", ").count(), 2);
    }

    #[test]
    fn choices_nest_and_escape() {
        assert_eq!(
            all("{a {small|big} dog|a cat}"),
            ["a big dog", "a cat", "a small dog"].map(String::from).into()
        );
        assert_eq!(resolve(r"\{a|b\}", 1), "{a|b}");
        assert_eq!(all(r"{a\|b|c}"), ["a|b", "c"].map(String::from).into());
        // braces that are not a choice keep the choices inside them
        assert_eq!(all("{x {a|b}}"), ["{x a}", "{x b}"].map(String::from).into());
    }

    #[test]
    fn each_text_draws_its_own_picks() {
        assert_eq!(text_seed(9, 4, "prompt"), text_seed(9, 4, "prompt"));
        assert_ne!(text_seed(9, 4, "prompt"), text_seed(9, 5, "prompt"));
        assert_ne!(text_seed(9, 4, "prompt"), text_seed(9, 4, "negative"));
        assert_ne!(text_seed(9, 4, "prompt"), text_seed(10, 4, "prompt"));
        // through a text's own seed, every option still comes up, about as often
        let mut seen = std::collections::BTreeMap::new();
        for k in 0..3000 {
            *seen
                .entry(resolve("{red|green|blue}", text_seed(k, 2, "prompt")))
                .or_insert(0) += 1;
        }
        assert_eq!(seen.len(), 3);
        assert!(seen.values().all(|n| (850..1150).contains(n)), "{seen:?}");
    }
}
