//! Numbers as a person reads them, for the wording of notices.
//!
//! Reports carry their figures in full, as numbers. A notice is a sentence,
//! and a sentence wants `79.02 mm`, not `79.01615639080804`.

/// `value` to at most `decimals` places, without trailing zeros and without
/// a minus sign on a zero.
pub(crate) fn number(value: f64, decimals: usize) -> String {
    if !value.is_finite() {
        return value.to_string();
    }
    let text = format!("{value:.decimals$}");
    let text = if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.')
    } else {
        &text
    };
    if text
        .trim_start_matches('-')
        .chars()
        .all(|c| c == '0' || c == '.')
    {
        "0".to_owned()
    } else {
        text.to_owned()
    }
}

/// A length: `79.02 mm`.
pub(crate) fn mm(value: f64) -> String {
    format!("{} mm", number(value, 2))
}

/// An angle: `3.43°`.
pub(crate) fn degrees(value: f64) -> String {
    format!("{}°", number(value, 2))
}

/// A share: `36.2 percent`.
pub(crate) fn percent(value: f64) -> String {
    format!("{} percent", number(value, 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_trimmed_and_zero_has_no_sign() {
        assert_eq!(number(79.016_156, 2), "79.02");
        assert_eq!(number(88.0, 2), "88");
        assert_eq!(number(110.5, 2), "110.5");
        assert_eq!(number(100.0, 0), "100");
        assert_eq!(number(-0.001, 2), "0");
        assert_eq!(number(0.0, 2), "0");
        assert_eq!(number(-2.9, 2), "-2.9");
        assert_eq!(number(0.004, 2), "0");
        assert_eq!(number(1200.0, 1), "1200");
        assert_eq!(number(f64::NAN, 2), "NaN");
        assert_eq!(mm(71.4), "71.4 mm");
        assert_eq!(degrees(3.433_63), "3.43°");
        assert_eq!(percent(36.171_57), "36.2 percent");
    }
}
