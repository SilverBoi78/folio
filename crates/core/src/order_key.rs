const DIGITS: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
const INT_DIGITS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";

pub fn key_after(last: Option<&str>) -> String {
    match last.filter(|k| is_valid(k)) {
        None => "a0".to_owned(),
        Some(a) => {
            let int = integer_part(a).expect("validated");
            match increment_integer(int) {
                Some(next) => next,
                None => format!("{int}{}", midpoint(&a[int.len()..], None)),
            }
        }
    }
}

pub fn keys_after(last: Option<&str>, n: usize) -> Vec<String> {
    let mut keys = Vec::with_capacity(n);
    let mut prev = last.filter(|k| is_valid(k)).map(str::to_owned);
    for _ in 0..n {
        let next = key_after(prev.as_deref());
        keys.push(next.clone());
        prev = Some(next);
    }
    keys
}

pub fn is_valid(key: &str) -> bool {
    if !key.is_ascii() || key.is_empty() {
        return false;
    }
    let Some(int) = integer_part(key) else {
        return false;
    };
    if key == smallest_integer() || int[1..].bytes().any(|b| digit(b).is_none()) {
        return false;
    }
    let frac = &key[int.len()..];
    frac.bytes().all(|b| digit(b).is_some()) && !frac.ends_with('0')
}

fn digit(b: u8) -> Option<usize> {
    DIGITS.iter().position(|&d| d == b)
}

fn int_digit(b: u8) -> Option<usize> {
    INT_DIGITS.iter().position(|&d| d == b)
}

fn integer_length(head: u8) -> Option<usize> {
    let i = int_digit(head)?;
    let half = INT_DIGITS.len() / 2;
    Some(if i < half { half - i + 1 } else { i - half + 2 })
}

fn integer_part(key: &str) -> Option<&str> {
    let len = integer_length(*key.as_bytes().first()?)?;
    (len <= key.len()).then(|| &key[..len])
}

fn smallest_integer() -> String {
    let mut s = String::from(INT_DIGITS[0] as char);
    s.push_str(&"0".repeat(INT_DIGITS.len() / 2));
    s
}

fn increment_integer(x: &str) -> Option<String> {
    let bytes = x.as_bytes();
    let head = bytes[0];
    let mut trailing = String::new();
    for i in (1..bytes.len()).rev() {
        let d = digit(bytes[i])? + 1;
        if d == DIGITS.len() {
            trailing.insert(0, '0');
        } else {
            return Some(format!("{}{}{}", &x[..i], DIGITS[d] as char, trailing));
        }
    }
    let head_index = int_digit(head)?;
    if head_index == INT_DIGITS.len() - 1 {
        return None;
    }
    let h = INT_DIGITS[head_index + 1];
    let delta = integer_length(h)? as isize - integer_length(head)? as isize;
    let rest = match delta.cmp(&0) {
        std::cmp::Ordering::Greater => format!("{trailing}0"),
        std::cmp::Ordering::Less => trailing[1..].to_owned(),
        std::cmp::Ordering::Equal => trailing,
    };
    Some(format!("{}{rest}", h as char))
}

fn midpoint(a: &str, b: Option<&str>) -> String {
    if let Some(b) = b {
        let (ab, bb) = (a.as_bytes(), b.as_bytes());
        let mut n = 0;
        while n < bb.len() && ab.get(n).copied().unwrap_or(b'0') == bb[n] {
            n += 1;
        }
        if n > 0 {
            let rest_a = if n <= a.len() { &a[n..] } else { "" };
            return format!("{}{}", &b[..n], midpoint(rest_a, Some(&b[n..])));
        }
    }
    let digit_a = a.bytes().next().and_then(digit).unwrap_or(0);
    let digit_b = b
        .and_then(|b| b.bytes().next())
        .and_then(digit)
        .unwrap_or(DIGITS.len());
    if digit_b - digit_a > 1 {
        let mid = ((digit_a + digit_b) as f64 * 0.5).round() as usize;
        return (DIGITS[mid] as char).to_string();
    }
    match b {
        Some(b) if b.len() > 1 => b[..1].to_owned(),
        _ => {
            let rest = if a.is_empty() { "" } else { &a[1..] };
            format!("{}{}", DIGITS[digit_a] as char, midpoint(rest, None))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_the_javascript_library() {
        assert_eq!(key_after(None), "a0");
        assert_eq!(key_after(Some("a0")), "a1");
        assert_eq!(key_after(Some("a9")), "aA");
        assert_eq!(key_after(Some("az")), "b00");
        assert_eq!(key_after(Some("b0z")), "b10");
        assert_eq!(key_after(Some("a0V")), "a1");
        assert_eq!(key_after(Some("Zz")), "a0");
        assert_eq!(
            key_after(Some("zzzzzzzzzzzzzzzzzzzzzzzzzzz")),
            "zzzzzzzzzzzzzzzzzzzzzzzzzzzV"
        );
        assert_eq!(keys_after(None, 3), ["a0", "a1", "a2"]);
    }

    #[test]
    fn keys_keep_sorting_after_any_valid_key() {
        let mut key = "a0".to_owned();
        for _ in 0..5000 {
            let next = key_after(Some(&key));
            assert!(next > key, "{next} should sort after {key}");
            assert!(is_valid(&next), "{next}");
            key = next;
        }
    }

    #[test]
    fn invalid_keys_are_treated_as_missing() {
        for bad in ["", "a", "a00", "!x", "a0é", "A00000000000000000000000000"] {
            assert!(!is_valid(bad), "{bad}");
            assert_eq!(key_after(Some(bad)), "a0");
        }
    }
}
