use std::fmt;
use std::str::FromStr;

use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::error::ClockworkError;

const RANDOM_LENGTH: usize = 32;
const MILLIS_LENGTH: usize = 13;

/// The id of a recorded request, as the `X-Clockwork-Id` header carries it: the start time in
/// milliseconds, then 32 random letters and digits, such as
/// `1796630400000-Hk3V9qT2LmN8pXr4ZbW7cY1dF6gJ0sA5`.
///
/// Parsing accepts only that shape, so a route parameter that isn't an id answers `404`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct RequestId(String);

impl RequestId {
    #[must_use]
    pub(crate) fn generate(started: Timestamp) -> Self {
        let millis = started.as_millisecond().max(0);
        Self(format!(
            "{millis:0MILLIS_LENGTH$}-{}",
            laravel::str::random(RANDOM_LENGTH)
        ))
    }

    /// The id as text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// When the request started.
    #[must_use]
    pub fn started(&self) -> Option<Timestamp> {
        let (millis, _) = self.0.split_once('-')?;
        Timestamp::from_millisecond(millis.parse().ok()?).ok()
    }
}

impl FromStr for RequestId {
    type Err = ClockworkError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let well_formed = text.split_once('-').is_some_and(|(millis, random)| {
            millis.len() == MILLIS_LENGTH
                && millis.bytes().all(|byte| byte.is_ascii_digit())
                && random.len() == RANDOM_LENGTH
                && random.bytes().all(|byte| byte.is_ascii_alphanumeric())
        });

        if well_formed {
            Ok(Self(text.to_owned()))
        } else {
            Err(ClockworkError::InvalidId(text.chars().take(64).collect()))
        }
    }
}

impl TryFrom<String> for RequestId {
    type Error = ClockworkError;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        text.parse()
    }
}

impl From<RequestId> for String {
    fn from(id: RequestId) -> Self {
        id.0
    }
}

impl fmt::Display for RequestId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const VALID: &str = "1796630400000-Hk3V9qT2LmN8pXr4ZbW7cY1dF6gJ0sA5";

    #[test]
    fn accepts_the_ids_it_generates() {
        let id: RequestId = VALID.parse().unwrap();

        assert_eq!(id.as_str(), VALID);
        assert_eq!(id.started().unwrap().as_millisecond(), 1_796_630_400_000);
    }

    #[test]
    fn rejects_anything_that_could_leave_the_storage_directory() {
        for text in [
            "",
            "latest",
            "..",
            "../../.env",
            "1796630400000-../../../../etc/passwd",
            "1796630400000-Hk3V9qT2LmN8pXr4ZbW7cY1dF6gJ0s/5",
            "1796630400000-Hk3V9qT2LmN8pXr4ZbW7cY1dF6gJ0s.5",
            "1796630400000-Hk3V9qT2LmN8pXr4ZbW7cY1dF6gJ0sA5/",
            "1796630400000-Hk3V9qT2LmN8pXr4ZbW7cY1dF6gJ0sA5.json",
            "1796630400000-Hk3V9qT2LmN8pXr4ZbW7cY1dF6gJ0sÁ5",
            "179663040000-Hk3V9qT2LmN8pXr4ZbW7cY1dF6gJ0sA5",
            "1796630400000_Hk3V9qT2LmN8pXr4ZbW7cY1dF6gJ0sA5",
            "1796630400000-Hk3V9qT2LmN8pXr4ZbW7cY1dF6gJ0sA5%2F",
        ] {
            assert!(text.parse::<RequestId>().is_err(), "{text:?} was accepted");
        }
    }
}
