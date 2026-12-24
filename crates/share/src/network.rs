use std::fmt;
use std::str::FromStr;

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use serde::Serialize;

use crate::error::ShareError;

/// Everything except RFC 3986's unreserved characters, so each value is a single URL component.
const COMPONENT: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

/// A network or app a page can be shared to.
///
/// Its name is lowercase, as in `"whatsapp"` or `"linkedin"`: [`FromStr`] reads it, [`Display`]
/// writes it, and it serializes as that name.
///
/// ```
/// use laravel_share::Network;
///
/// let network: Network = "LinkedIn".parse()?;
/// assert_eq!(network, Network::LinkedIn);
/// assert_eq!(network.to_string(), "linkedin");
/// assert!("myspace".parse::<Network>().is_err());
/// # Ok::<(), laravel_share::ShareError>(())
/// ```
///
/// [`Display`]: fmt::Display
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum Network {
    /// WhatsApp, with the text and the URL as one message.
    WhatsApp,
    /// Telegram.
    Telegram,
    /// Facebook, which takes only the URL.
    Facebook,
    /// X, formerly Twitter.
    X,
    /// LinkedIn, which takes only the URL.
    LinkedIn,
    /// Reddit, with the text as the post's title.
    Reddit,
    /// An email, with the text as the subject, on one line, and the URL as the body.
    Email,
}

impl Network {
    /// Every network, in the order this package documents them.
    pub const ALL: &[Self] = &[
        Self::WhatsApp,
        Self::Telegram,
        Self::Facebook,
        Self::X,
        Self::LinkedIn,
        Self::Reddit,
        Self::Email,
    ];

    /// The lowercase name, such as `"whatsapp"`.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::WhatsApp => "whatsapp",
            Self::Telegram => "telegram",
            Self::Facebook => "facebook",
            Self::X => "x",
            Self::LinkedIn => "linkedin",
            Self::Reddit => "reddit",
            Self::Email => "email",
        }
    }

    /// The name as people write it, such as `"WhatsApp"`. It is the text of the links that
    /// [`Share::html`](crate::Share::html) writes.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::WhatsApp => "WhatsApp",
            Self::Telegram => "Telegram",
            Self::Facebook => "Facebook",
            Self::X => "X",
            Self::LinkedIn => "LinkedIn",
            Self::Reddit => "Reddit",
            Self::Email => "Email",
        }
    }

    /// Whether the link opens a page. `mailto:` opens the mail app, and in a new tab it leaves
    /// that tab empty.
    pub(crate) const fn opens_a_page(self) -> bool {
        !matches!(self, Self::Email)
    }

    pub(crate) fn share_url(self, page: &str, text: &str) -> String {
        let message = if text.is_empty() {
            page.to_owned()
        } else {
            format!("{text} {page}")
        };
        let subject = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let (base, parameters) = match self {
            Self::WhatsApp => ("https://wa.me/", vec![("text", message.as_str())]),
            Self::Telegram => (
                "https://t.me/share/url",
                vec![("url", page), ("text", text)],
            ),
            Self::Facebook => (
                "https://www.facebook.com/sharer/sharer.php",
                vec![("u", page)],
            ),
            Self::X => (
                "https://x.com/intent/tweet",
                vec![("url", page), ("text", text)],
            ),
            Self::LinkedIn => (
                "https://www.linkedin.com/sharing/share-offsite/",
                vec![("url", page)],
            ),
            Self::Reddit => (
                "https://www.reddit.com/submit",
                vec![("url", page), ("title", text)],
            ),
            Self::Email => (
                "mailto:",
                vec![("subject", subject.as_str()), ("body", page)],
            ),
        };

        let mut url = base.to_owned();
        let mut separator = '?';
        for (name, value) in parameters
            .into_iter()
            .filter(|(_, value)| !value.is_empty())
        {
            url.push(separator);
            url.push_str(name);
            url.push('=');
            url.extend(utf8_percent_encode(value, COMPONENT));
            separator = '&';
        }
        url
    }
}

impl fmt::Display for Network {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// Reads a network's name, ignoring case and surrounding spaces. `"twitter"`, X's name in the PHP
/// package, is read as [`Network::X`].
impl FromStr for Network {
    type Err = ShareError;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        let name = name.trim();
        if name.eq_ignore_ascii_case("twitter") {
            return Ok(Self::X);
        }
        Self::ALL
            .iter()
            .copied()
            .find(|network| network.name().eq_ignore_ascii_case(name))
            .ok_or_else(|| ShareError::UnknownNetwork {
                name: name.to_owned(),
            })
    }
}
