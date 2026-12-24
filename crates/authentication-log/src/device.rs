use std::net::IpAddr;

use laravel::http::{Request, header};

pub(crate) const MAX_USER_AGENT_CHARS: usize = 512;

#[derive(Debug)]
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

/// Whether two stored user agents are of the same browser on the same system, whatever their
/// versions, so an update isn't a new device.
pub(crate) fn is_same_browser(one: &str, other: &str) -> bool {
    without_versions(one) == without_versions(other)
}

/// The user agent without what an update changes: whatever follows a slash, as in `Firefox/133.0`
/// or `Mobile/15E148`, and the numbers after `rv:` and the name of a system.
fn without_versions(user_agent: &str) -> String {
    let mut kept = String::with_capacity(user_agent.len());
    let mut characters = user_agent.chars();

    while let Some(character) = characters.next() {
        let is_version = kept.ends_with('/')
            || character.is_ascii_digit()
                && ["rv:", " OS ", " OS X ", "Android "]
                    .iter()
                    .any(|name| kept.ends_with(name));

        if is_version && !ends_version(character) {
            kept.extend(characters.by_ref().find(|next| ends_version(*next)));
        } else {
            kept.push(character);
        }
    }

    kept
}

const fn ends_version(character: char) -> bool {
    matches!(character, ' ' | ';' | ')' | ',')
}

/// The browsers and systems that an email may name, each with what a user agent has to contain.
/// Most browsers also name the ones they derive from, as Chrome does with Safari, so the order
/// matters.
const BROWSERS: [(&str, &[&str]); 5] = [
    ("Edge", &["Edg/", "Edge/", "EdgA/", "EdgiOS/"]),
    ("Opera", &["OPR/", "OPiOS/", "Opera"]),
    ("Firefox", &["Firefox/", "FxiOS/"]),
    ("Chrome", &["Chrome/", "CriOS/"]),
    ("Safari", &["Safari/"]),
];
const SYSTEMS: [(&str, &[&str]); 7] = [
    ("iPad", &["iPad"]),
    ("iPhone", &["iPhone"]),
    ("Android", &["Android"]),
    ("Windows", &["Windows"]),
    ("Mac", &["Macintosh"]),
    ("ChromeOS", &["CrOS"]),
    ("Linux", &["Linux"]),
];

/// The browser and system of a user agent, such as `Safari on iPhone`, for an email. The client
/// writes the user agent, so none of its text is repeated.
pub(crate) fn describe_user_agent(user_agent: &str) -> String {
    let name_in = |names: &[(&'static str, &[&str])]| {
        names
            .iter()
            .find(|(_, marks)| marks.iter().any(|mark| user_agent.contains(mark)))
            .map(|(name, _)| *name)
    };

    match (name_in(&BROWSERS), name_in(&SYSTEMS)) {
        (Some(browser), Some(system)) => format!("{browser} on {system}"),
        (Some(browser), None) => browser.to_owned(),
        (None, Some(system)) => format!("Unknown on {system}"),
        (None, None) => "Unknown".to_owned(),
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

    const CHROME: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 \
        (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
    const EDGE: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 \
        (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 Edg/131.0.2903.86";
    const FIREFOX: &str = "Mozilla/5.0 (X11; Linux x86_64; rv:133.0) Gecko/20100101 Firefox/133.0";
    const IPHONE: &str = "Mozilla/5.0 (iPhone; CPU iPhone OS 18_1 like Mac OS X) \
        AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.1 Mobile/15E148 Safari/604.1";
    const PIXEL: &str = "Mozilla/5.0 (Linux; Android 14; Pixel 8 Build/AP2A.240805.005) \
        AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.6778.81 Mobile Safari/537.36";

    #[test]
    fn an_update_keeps_the_browser_the_same() {
        for (before, changes) in [
            (CHROME, &[("131.0.0.0", "132.0.0.0")][..]),
            (EDGE, &[("131.0", "132.0")]),
            (FIREFOX, &[("133.0", "134.0")]),
            (
                IPHONE,
                &[("18_1", "18_1_1"), ("18.1", "18.1.1"), ("15E148", "15F1")],
            ),
            (
                PIXEL,
                &[("Android 14", "Android 15"), ("AP2A.240805.005", "AP3A.1")],
            ),
        ] {
            let after = changes.iter().fold(before.to_owned(), |agent, (old, new)| {
                agent.replace(old, new)
            });

            assert_ne!(before, after);
            assert!(is_same_browser(before, &after), "{after}");
        }
    }

    #[test]
    fn other_browsers_and_models_are_not_the_same() {
        let agents = [CHROME, EDGE, FIREFOX, IPHONE, PIXEL, "", "Bot/1.0"];
        for (index, one) in agents.iter().enumerate() {
            for other in &agents[index + 1..] {
                assert!(!is_same_browser(one, other), "{one} and {other}");
            }
        }
        assert!(!is_same_browser(
            PIXEL,
            &PIXEL.replace("Pixel 8", "Pixel 9")
        ));
    }

    #[test]
    fn names_only_browsers_and_systems_it_knows() {
        for (agent, name) in [
            (CHROME, "Chrome on Windows"),
            (EDGE, "Edge on Windows"),
            (FIREFOX, "Firefox on Linux"),
            (IPHONE, "Safari on iPhone"),
            (PIXEL, "Chrome on Android"),
            ("Opera Mini", "Opera"),
            ("Call +1 555 0100 (Windows)", "Unknown on Windows"),
            ("", "Unknown"),
        ] {
            assert_eq!(describe_user_agent(agent), name);
        }
    }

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
}
