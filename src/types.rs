// Per-column type inference.
//
// We sample N values per column and pick the narrowest type that fits all
// of them. The hierarchy (narrow to wide) is:
//
//   Empty < Bool < Int < Float < Date < Text
//
// "Narrowest type that fits" means: scan every value, see what each can
// be parsed as, keep the widest result. So a column of [1, 2, 3] becomes
// Int, but [1, 2, 3.5] becomes Float, and [1, 2, hi] becomes Text.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColType {
    Empty,
    Bool,
    Int,
    Float,
    Date,
    Text,
}

impl ColType {
    pub fn align_right(self) -> bool {
        matches!(self, ColType::Int | ColType::Float)
    }
}

/// What type can this single value be parsed as?
fn classify(v: &str) -> ColType {
    let s = v.trim();
    if s.is_empty() {
        return ColType::Empty;
    }
    if matches_bool(s) {
        return ColType::Bool;
    }
    if s.parse::<i64>().is_ok() {
        return ColType::Int;
    }
    if s.parse::<f64>().is_ok() && !s.eq_ignore_ascii_case("nan") {
        return ColType::Float;
    }
    if matches_date(s) {
        return ColType::Date;
    }
    ColType::Text
}

fn matches_bool(s: &str) -> bool {
    matches!(
        s.to_ascii_lowercase().as_str(),
        "true" | "false" | "yes" | "no" | "y" | "n"
    )
}

/// Cheap date detection: matches YYYY-MM-DD, YYYY/MM/DD, ISO 8601 timestamps.
/// We don't validate ranges (so 2024-13-99 passes) — type inference doesn't
/// have to be a calendar.
fn matches_date(s: &str) -> bool {
    // Accept YYYY-MM-DD or YYYY/MM/DD followed by optional time.
    let bytes = s.as_bytes();
    if bytes.len() < 10 {
        return false;
    }
    let dash_or_slash = |b: u8| b == b'-' || b == b'/';
    bytes[0..4].iter().all(|b| b.is_ascii_digit())
        && dash_or_slash(bytes[4])
        && bytes[5..7].iter().all(|b| b.is_ascii_digit())
        && dash_or_slash(bytes[7])
        && bytes[8..10].iter().all(|b| b.is_ascii_digit())
        && (bytes.len() == 10 || matches!(bytes[10], b' ' | b'T'))
}

/// Combine two types into the wider of the two.
fn widen(a: ColType, b: ColType) -> ColType {
    use ColType::*;
    // Empty is "absorbed" by anything else: a column of [_, 1, 2] is Int.
    if matches!(a, Empty) {
        return b;
    }
    if matches!(b, Empty) {
        return a;
    }
    // Int promotes to Float when mixed.
    if (a == Int && b == Float) || (a == Float && b == Int) {
        return Float;
    }
    // Otherwise a difference means the column is heterogeneous → Text.
    if a == b {
        a
    } else {
        Text
    }
}

/// Infer a single column's type from a slice of sampled values.
pub fn infer_column(values: &[String]) -> ColType {
    let mut acc = ColType::Empty;
    for v in values {
        acc = widen(acc, classify(v));
        if acc == ColType::Text {
            // Once we hit Text, nothing widens further.
            break;
        }
    }
    acc
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(values: &[&str]) -> Vec<String> {
        values.iter().map(|v| v.to_string()).collect()
    }

    #[test]
    fn classifies_basic_types() {
        assert_eq!(classify(""), ColType::Empty);
        assert_eq!(classify("true"), ColType::Bool);
        assert_eq!(classify("YES"), ColType::Bool);
        assert_eq!(classify("42"), ColType::Int);
        assert_eq!(classify("-7"), ColType::Int);
        assert_eq!(classify("3.14"), ColType::Float);
        assert_eq!(classify("1e5"), ColType::Float);
        assert_eq!(classify("2024-01-15"), ColType::Date);
        assert_eq!(classify("2024-01-15 10:00:00"), ColType::Date);
        assert_eq!(classify("hello"), ColType::Text);
    }

    #[test]
    fn nan_isnt_a_float() {
        // f64::parse accepts "NaN" but treating it as numeric for table
        // alignment makes for ugly columns.
        assert_eq!(classify("NaN"), ColType::Text);
    }

    #[test]
    fn pure_int_column_stays_int() {
        assert_eq!(infer_column(&s(&["1", "2", "3"])), ColType::Int);
    }

    #[test]
    fn int_then_float_promotes_to_float() {
        assert_eq!(infer_column(&s(&["1", "2.5", "3"])), ColType::Float);
    }

    #[test]
    fn empty_values_dont_change_inference() {
        assert_eq!(infer_column(&s(&["", "1", "", "2"])), ColType::Int);
    }

    #[test]
    fn all_empty_stays_empty() {
        assert_eq!(infer_column(&s(&["", "", ""])), ColType::Empty);
    }

    #[test]
    fn mixed_types_collapse_to_text() {
        assert_eq!(
            infer_column(&s(&["1", "alice", "3"])),
            ColType::Text
        );
    }

    #[test]
    fn column_of_dates() {
        assert_eq!(
            infer_column(&s(&["2024-01-15", "2024-02-20", "2024-03-10"])),
            ColType::Date
        );
    }

    #[test]
    fn column_of_bools() {
        assert_eq!(
            infer_column(&s(&["true", "false", "yes", "no"])),
            ColType::Bool
        );
    }

    #[test]
    fn align_right_only_for_numbers() {
        assert!(ColType::Int.align_right());
        assert!(ColType::Float.align_right());
        assert!(!ColType::Text.align_right());
        assert!(!ColType::Date.align_right());
        assert!(!ColType::Bool.align_right());
    }
}
