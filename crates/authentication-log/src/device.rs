use std::net::IpAddr;

use laravel::http::{Request, header};

pub(crate) const MAX_USER_AGENT_CHARS: usize = 512;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Device {
    pub(crate) ip_address: IpAddr,
    pub(crate) user_agent: String,
}

impl Device {
    pub(crate) fn of(request: &Request) -> Self {
        let user_agent = request
            .headers()
            .get(header::USER_AGENT)
            .map(|value| String::from_utf8_lossy(value.as_bytes()));

        Self {
            ip_address: request.ip(),
            user_agent: sanitize_user_agent(user_agent.as_deref().unwrap_or_default()),
        }
    }
}

fn sanitize_user_agent(raw: &str) -> String {
    raw.chars()
        .filter(|character| !character.is_control())
        .take(MAX_USER_AGENT_CHARS)
        .collect::<String>()
        .trim()
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_an_ordinary_user_agent() {
        let agent = "Mozilla/5.0 (Macintosh; Intel Mac OS X 14_0) Firefox/133.0";

        assert_eq!(sanitize_user_agent(agent), agent);
    }

    #[test]
    fn truncates_long_user_agents_on_a_character_boundary() {
        let agent = "é".repeat(MAX_USER_AGENT_CHARS + 10);

        let sanitized = sanitize_user_agent(&agent);

        assert_eq!(sanitized.chars().count(), MAX_USER_AGENT_CHARS);
    }

    #[test]
    fn removes_control_characters_and_surrounding_spaces() {
        assert_eq!(
            sanitize_user_agent("  Bot/1.0\r\nX-Evil: 1\t "),
            "Bot/1.0X-Evil: 1"
        );
    }

    #[test]
    fn an_empty_user_agent_stays_empty() {
        assert_eq!(sanitize_user_agent(""), "");
    }
}
