#![forbid(unsafe_code)]

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RangeParseError;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ByteRange {
    OpenEnd { start: u64 },
    Closed { start: u64, end: u64 },
    Suffix { length: u64 },
}

impl ByteRange {
    pub fn parse(value: &str) -> Result<Self, RangeParseError> {
        let (unit, spec) = value.split_once('=').ok_or(RangeParseError)?;
        if !unit.eq_ignore_ascii_case("bytes") || spec.is_empty() || spec.contains(',') {
            return Err(RangeParseError);
        }
        if let Some(suffix) = spec.strip_prefix('-') {
            let length = parse_decimal(suffix)?;
            if length == 0 {
                return Err(RangeParseError);
            }
            return Ok(Self::Suffix { length });
        }
        let (start, end) = spec.split_once('-').ok_or(RangeParseError)?;
        let start = parse_decimal(start)?;
        if end.is_empty() {
            return Ok(Self::OpenEnd { start });
        }
        let end = parse_decimal(end)?;
        if end < start {
            return Err(RangeParseError);
        }
        Ok(Self::Closed { start, end })
    }

    pub fn resolve(self, length: u64) -> Option<(u64, u64)> {
        if length == 0 {
            return None;
        }
        let last = length - 1;
        let (start, end) = match self {
            Self::OpenEnd { start } => (start, last),
            Self::Closed { start, end } => (start, end.min(last)),
            Self::Suffix { length: suffix } => (length.saturating_sub(suffix), last),
        };
        (start <= end && start < length).then_some((start, end))
    }
}

fn parse_decimal(value: &str) -> Result<u64, RangeParseError> {
    if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(RangeParseError);
    }
    value.parse().map_err(|_| RangeParseError)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn parses_single_ranges_and_rejects_multipart() {
        assert_eq!(
            ByteRange::parse("bytes=0-99").unwrap().resolve(1000),
            Some((0, 99))
        );
        assert_eq!(
            ByteRange::parse("bytes=900-").unwrap().resolve(1000),
            Some((900, 999))
        );
        assert_eq!(
            ByteRange::parse("bytes=-128").unwrap().resolve(1000),
            Some((872, 999))
        );
        assert_eq!(
            ByteRange::parse("bytes=-2000").unwrap().resolve(1000),
            Some((0, 999))
        );
        assert!(ByteRange::parse("bytes=0-1,3-4").is_err());
        assert!(ByteRange::parse("items=0-1").is_err());
        assert!(ByteRange::parse("bytes=-0").is_err());
    }

    #[test]
    fn resolves_bounds_and_empty_objects() {
        assert_eq!(
            ByteRange::parse("bytes=999-2000").unwrap().resolve(1000),
            Some((999, 999))
        );
        assert!(
            ByteRange::parse("bytes=1000-")
                .unwrap()
                .resolve(1000)
                .is_none()
        );
        assert!(ByteRange::parse("bytes=0-0").unwrap().resolve(0).is_none());
    }
}
