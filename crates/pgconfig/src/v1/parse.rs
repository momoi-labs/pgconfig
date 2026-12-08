//! The parsers of the v1 inputs. They accept what Go's `strconv` and the old
//! byte parser accepted, and their errors read the same, because REST v1
//! returns those messages to the caller.

use std::fmt;
use std::num::IntErrorKind;

use crate::bytes::{GB, KB, MB, TB};
use crate::version::PgMajor;

/// A number Go's `strconv` would reject, with the message it would give.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseNumberError {
    function: &'static str,
    input: String,
    out_of_range: bool,
}

impl fmt::Display for ParseNumberError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let problem = if self.out_of_range {
            "value out of range"
        } else {
            "invalid syntax"
        };
        write!(
            f,
            "strconv.{}: parsing {:?}: {problem}",
            self.function, self.input
        )
    }
}

impl std::error::Error for ParseNumberError {}

/// Parses a PostgreSQL version the v1 way, as a `float32`. `17.10` becomes
/// `17.1`, and any number is accepted.
pub fn parse_pg_version(text: &str) -> Result<f32, ParseNumberError> {
    let error = |out_of_range| ParseNumberError {
        function: "ParseFloat",
        input: text.to_string(),
        out_of_range,
    };
    let value: f32 = text.parse().map_err(|_| error(false))?;
    let names_infinity = text
        .trim_start_matches(['+', '-'])
        .to_ascii_lowercase()
        .starts_with("inf");
    if value.is_infinite() && !names_infinity {
        return Err(error(true));
    }
    Ok(value)
}

/// Parses an integer the way Go's `strconv.Atoi` did.
pub fn parse_int(text: &str) -> Result<i64, ParseNumberError> {
    text.parse::<i64>().map_err(|err| ParseNumberError {
        function: "Atoi",
        input: text.to_string(),
        out_of_range: matches!(
            err.kind(),
            IntErrorKind::PosOverflow | IntErrorKind::NegOverflow
        ),
    })
}

/// Parses an amount of memory the v1 way: the leading digits, then a unit of
/// `kb`, `mb`, `gb`, or `tb` in any case. Any other suffix means bytes, and a
/// text that does not start with a digit is zero. Nothing is an error.
pub fn parse_bytes(text: &str) -> i64 {
    let digits = text.bytes().take_while(u8::is_ascii_digit).count();
    let (number, unit) = text.split_at(digits);
    let Ok(amount) = number.parse::<f64>() else {
        return 0;
    };
    let scale = match unit.trim().to_lowercase().as_str() {
        "kb" => KB,
        "mb" => MB,
        "gb" => GB,
        "tb" => TB,
        _ => 1,
    };
    (amount as i64).wrapping_mul(scale)
}

/// Formats a v1 float version the way the Go API formatted it: one decimal
/// below 10, none from 10 on (`13.5` rounds to `14`).
pub fn format_version(pg_version: f32) -> String {
    if pg_version < 10.0 {
        format!("{pg_version:.1}")
    } else {
        format!("{pg_version:.0}")
    }
}

/// The PostgreSQL major release key in `pg-docs.yml` for a v1 float version.
///
/// Follows the real major version instead of rounding (`17.6` -> `"17"`,
/// `9.65` -> `"9.6"`), and returns `None` when no supported major contains the
/// float (ADR 0005).
pub fn doc_release(pg_version: f32) -> Option<String> {
    PgMajor::supported().find_map(|major| {
        major
            .rule_scale_range()
            .contains(&pg_version)
            .then(|| major.to_string())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_version_is_a_float() {
        assert_eq!(parse_pg_version("17.10"), Ok(17.1));
        assert_eq!(parse_pg_version("9.60"), Ok(9.6));
        assert_eq!(parse_pg_version("1e1"), Ok(10.0));
    }

    #[test]
    fn a_bad_version_reads_like_a_strconv_error() {
        assert_eq!(
            parse_pg_version("abc").unwrap_err().to_string(),
            "strconv.ParseFloat: parsing \"abc\": invalid syntax"
        );
        assert_eq!(
            parse_pg_version("1e50").unwrap_err().to_string(),
            "strconv.ParseFloat: parsing \"1e50\": value out of range"
        );
    }

    #[test]
    fn a_bad_integer_reads_like_a_strconv_error() {
        assert_eq!(
            parse_int("1.5").unwrap_err().to_string(),
            "strconv.Atoi: parsing \"1.5\": invalid syntax"
        );
        assert_eq!(
            parse_int("99999999999999999999").unwrap_err().to_string(),
            "strconv.Atoi: parsing \"99999999999999999999\": value out of range"
        );
    }

    #[test]
    fn bytes_are_parsed_permissively() {
        for (text, bytes) in [
            ("2GB", 2 * GB),
            ("2gb", 2 * GB),
            ("2 GB", 2 * GB),
            ("100kb", 100 * KB),
            ("2048", 2048),
            ("2G", 2),
            ("1.5GB", 1),
            ("abc", 0),
            ("", 0),
            (" 2GB", 0),
        ] {
            assert_eq!(parse_bytes(text), bytes, "{text:?}");
        }
    }

    #[test]
    fn the_documentation_key_rounds_the_float() {
        assert_eq!(format_version(9.6), "9.6");
        assert_eq!(format_version(18.0), "18");
        assert_eq!(format_version(13.5), "14");
        assert_eq!(format_version(12.5), "12");
    }

    #[test]
    fn doc_release_covers_every_supported_major() {
        for major in crate::PgMajor::supported() {
            let expected = major.to_string();
            let parsed = parse_pg_version(&expected).unwrap();
            assert_eq!(doc_release(parsed).as_deref(), Some(expected.as_str()));
        }
    }

    #[test]
    fn doc_release_follows_the_real_major_for_fractional_versions() {
        for (input, expected) in [
            ("9.1", "9.1"),
            ("9.15", "9.1"),
            ("9.19", "9.1"),
            ("9.199999", "9.1"),
            ("9.2", "9.2"),
            ("9.25", "9.2"),
            ("9.3", "9.3"),
            ("9.35", "9.3"),
            ("9.399999", "9.3"),
            ("9.4", "9.4"),
            ("9.45", "9.4"),
            ("9.5", "9.5"),
            ("9.55", "9.5"),
            ("9.6", "9.6"),
            ("9.60", "9.6"),
            ("9.65", "9.6"),
            ("9.69", "9.6"),
            ("10", "10"),
            ("10.5", "10"),
            ("1e1", "10"),
            ("12.5", "12"),
            ("13.5", "13"),
            ("17.10", "17"),
            ("17.6", "17"),
            ("17.9", "17"),
            ("18.0", "18"),
            ("18.5", "18"),
            ("18.6", "18"),
            ("18.7", "18"),
            ("19", "19"),
            ("19.5", "19"),
            ("19.6", "19"),
            ("19.99", "19"),
        ] {
            let parsed = parse_pg_version(input).unwrap();
            assert_eq!(
                doc_release(parsed).as_deref(),
                Some(expected),
                "input {input:?} (f32={parsed:?})"
            );
        }
    }

    #[test]
    fn doc_release_is_none_outside_supported_majors() {
        for input in [
            "0", "-1", "8.4", "9", "9.0", "9.05", "9.099999", "9.7", "9.99", "9.999999", "20",
            "20.1", "100",
        ] {
            let parsed = parse_pg_version(input).unwrap();
            assert_eq!(
                doc_release(parsed),
                None,
                "input {input:?} (f32={parsed:?})"
            );
        }
        assert_eq!(doc_release(f32::NAN), None);
        assert_eq!(doc_release(f32::INFINITY), None);
        assert_eq!(doc_release(f32::NEG_INFINITY), None);
    }
}
