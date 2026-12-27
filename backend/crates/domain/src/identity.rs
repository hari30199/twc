use serde::{Deserialize, Serialize};

/// Identity verification state. Independent of account status, professional
/// approval and paid entitlements (PRD section 2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IdentityStatus {
    NotStarted,
    Pending,
    UnderReview,
    Verified,
    Rejected,
    Expired,
    Revoked,
}

impl IdentityStatus {
    pub const ALL: [Self; 7] = [
        Self::NotStarted,
        Self::Pending,
        Self::UnderReview,
        Self::Verified,
        Self::Rejected,
        Self::Expired,
        Self::Revoked,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::NotStarted => "not_started",
            Self::Pending => "pending",
            Self::UnderReview => "under_review",
            Self::Verified => "verified",
            Self::Rejected => "rejected",
            Self::Expired => "expired",
            Self::Revoked => "revoked",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|v| v.as_str() == s)
    }

    /// Revoked is final here: restoring it needs a support decision, not a retry.
    pub fn can_become(self, next: Self) -> bool {
        use IdentityStatus::*;
        matches!(
            (self, next),
            (NotStarted | Rejected | Expired, Pending)
                | (Pending, UnderReview | Verified | Rejected)
                | (UnderReview, Verified | Rejected)
                | (Verified, Expired | Revoked)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verification_cannot_be_skipped_or_self_restored() {
        use IdentityStatus::*;
        assert!(!NotStarted.can_become(Verified));
        assert!(!Rejected.can_become(Verified));
        assert!(IdentityStatus::ALL.iter().all(|s| !Revoked.can_become(*s)));
        assert!(Expired.can_become(Pending));
    }

    #[test]
    fn status_strings_round_trip() {
        for s in IdentityStatus::ALL {
            assert_eq!(IdentityStatus::parse(s.as_str()), Some(s));
        }
    }
}
