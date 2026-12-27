/// Phone number in E.164 form, e.g. +919876543210.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Phone(String);

impl Phone {
    /// Accepts spaces and hyphens as separators; a country code is required.
    pub fn parse(raw: &str) -> Option<Self> {
        let s: String = raw.chars().filter(|c| !matches!(c, ' ' | '-')).collect();
        let digits = s.strip_prefix('+')?;
        let ok = (8..=15).contains(&digits.len())
            && digits.bytes().all(|b| b.is_ascii_digit())
            && !digits.starts_with('0');
        ok.then_some(Self(s))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phone_is_normalised_and_validated() {
        assert_eq!(
            Phone::parse("+91 98765-43210").unwrap().as_str(),
            "+919876543210"
        );
        for bad in [
            "9876543210",
            "+0123456789",
            "+91abc4567890",
            "+123",
            "+1234567890123456",
            "",
        ] {
            assert!(Phone::parse(bad).is_none(), "{bad}");
        }
    }
}
