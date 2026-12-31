//! Making numbers of what the OS engine read, its usual slips forgiven.

/// Letters OCR mistakes for digits in game fonts, mapped to the digit.
fn digitish(c: char) -> Option<char> {
    match c {
        '0'..='9' => Some(c),
        'O' | 'o' | 'D' | 'Q' => Some('0'),
        'l' | 'I' | '|' | 'i' | '!' => Some('1'),
        'Z' | 'z' => Some('2'),
        'S' | 's' => Some('5'),
        'B' => Some('8'),
        'G' | 'b' => Some('6'),
        _ => None,
    }
}

/// Every run of digits in `s`, as numbers. A letter beside a digit that OCR often mistakes for one
/// counts as one ("1O" is 10); elsewhere letters split runs.
fn runs(s: &str) -> Vec<u32> {
    let chars: Vec<char> = s.chars().collect();
    let is_digit = |i: usize| chars.get(i).is_some_and(char::is_ascii_digit);
    let digit = |(i, &c): (usize, &char)| {
        let beside_one = is_digit(i + 1) || i.checked_sub(1).is_some_and(is_digit);
        digitish(c).filter(|_| c.is_ascii_digit() || beside_one)
    };
    let digits = chars.iter().enumerate().map(|c| digit(c).unwrap_or(' '));
    let digits: String = digits.collect();
    let numbers = digits.split_whitespace().map(str::parse);
    numbers.filter_map(Result::ok).collect()
}

/// A whole field that is one number, OCR's usual slips forgiven: "12", "l2", "O".
pub fn number(s: &str) -> Option<u32> {
    let s: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    let digits: Option<String> = s.chars().map(digitish).collect();
    match digits {
        Some(d) => d.parse().ok(),
        None => match runs(&s)[..] {
            [n] => Some(n),
            _ => None,
        },
    }
}

/// "2-1" (or "2 - 1", "2—1"): stage and round.
pub fn stage(s: &str) -> Option<(u8, u8)> {
    let (stage, round) = match runs(s)[..] {
        [stage, round] => (stage, round),
        // The dash read as nothing: "21".
        [both] => (both / 10, both % 10),
        _ => return None,
    };
    let one_digit = |n: u32| u8::try_from(n).ok().filter(|n| (1..=9).contains(n));
    Some((one_digit(stage)?, one_digit(round)?))
}

/// "2/6": a current and a needed amount.
pub fn fraction(s: &str) -> Option<(u32, u32)> {
    let (a, b) = s.split_once('/')?;
    Some((number(a)?, number(b)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_forgive_ocr_slips_inside_runs() {
        assert_eq!(runs("Lvl. 3"), vec![3]);
        assert_eq!(runs("1O0"), vec![100]);
        assert_eq!(runs("75% 25% 0%"), vec![75, 25, 0]);
        assert_eq!(runs("Kobold Sif 100"), vec![100]);
        assert_eq!(runs("99999999999 7"), vec![7]);
    }

    #[test]
    fn a_number_field_reads_whole() {
        assert_eq!(number("12"), Some(12));
        assert_eq!(number("l2"), Some(12));
        assert_eq!(number("O"), Some(0));
        assert_eq!(number(" 4 "), Some(4));
        assert_eq!(number(""), None);
        assert_eq!(number("ab"), None);
    }

    #[test]
    fn stages_read_with_or_without_the_dash() {
        assert_eq!(stage("2-1"), Some((2, 1)));
        assert_eq!(stage("4 — 7"), Some((4, 7)));
        assert_eq!(stage("21"), Some((2, 1)));
        assert_eq!(stage("20"), None);
        assert_eq!(stage("2-10"), None);
        assert_eq!(stage(""), None);
    }

    #[test]
    fn fractions_split_on_the_slash() {
        assert_eq!(fraction("2/6"), Some((2, 6)));
        assert_eq!(fraction("10/20"), Some((10, 20)));
        assert_eq!(fraction("2 6"), None);
    }
}
