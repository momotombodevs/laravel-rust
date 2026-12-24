use laravel::view::Html;
use serde::Serialize;
use url::Url;

use crate::error::ShareError;
use crate::network::Network;

/// Share links for one page, for the networks you pick, in the order you pick them.
///
/// ```
/// use laravel_share::{Network, Share};
///
/// let links = Share::page("https://venis.app/e/abc123", "Te invito a mi cumpleaños")?
///     .whatsapp()
///     .telegram()
///     .x()
///     .links();
///
/// assert_eq!(links[0].network, Network::WhatsApp);
/// assert_eq!(
///     links[0].url,
///     "https://wa.me/?text=Te%20invito%20a%20mi%20cumplea%C3%B1os%20https%3A%2F%2Fvenis.app%2Fe%2Fabc123"
/// );
/// # Ok::<(), laravel_share::ShareError>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Share {
    page: String,
    text: String,
    networks: Vec<Network>,
    class: String,
}

/// One network's share link. It serializes as `{"network": "whatsapp", "url": "https://wa.me/?text=..."}`,
/// ready to pass as an Inertia prop.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct ShareLink {
    /// The network the link shares to.
    pub network: Network,
    /// The link, with the page and text percent-encoded.
    pub url: String,
}

impl Share {
    /// The longest page URL accepted, in bytes.
    pub const MAX_URL_LENGTH: usize = 2048;

    /// The longest text accepted, in bytes.
    pub const MAX_TEXT_LENGTH: usize = 1024;

    /// The `class` of the links [`html`](Self::html) writes, unless [`class`](Self::class)
    /// changes it.
    pub const DEFAULT_CLASS: &'static str = "share-link";

    /// Starts share links for `url`, with `text` as the message, title or subject. The text may
    /// be empty.
    ///
    /// # Errors
    ///
    /// Fails unless `url` is an absolute `http` or `https` URL without a user name or password, so
    /// a `javascript:` URL never reaches a link. Also fails when the URL is longer than
    /// [`MAX_URL_LENGTH`](Self::MAX_URL_LENGTH) or the text longer than
    /// [`MAX_TEXT_LENGTH`](Self::MAX_TEXT_LENGTH).
    pub fn page(url: impl AsRef<str>, text: impl Into<String>) -> Result<Self, ShareError> {
        let text = text.into();
        if text.len() > Self::MAX_TEXT_LENGTH {
            return Err(ShareError::TextTooLong {
                max: Self::MAX_TEXT_LENGTH,
            });
        }

        Ok(Self {
            page: page_url(url.as_ref())?,
            text,
            networks: Vec::new(),
            class: Self::DEFAULT_CLASS.to_owned(),
        })
    }

    /// Adds a network. A network that was already added keeps its first position.
    #[must_use]
    pub fn network(mut self, network: Network) -> Self {
        if !self.networks.contains(&network) {
            self.networks.push(network);
        }
        self
    }

    /// Adds several networks, in order, such as the configured
    /// [`default_networks`](crate::ShareConfig::default_networks).
    #[must_use]
    pub fn networks(self, networks: impl IntoIterator<Item = Network>) -> Self {
        networks.into_iter().fold(self, Self::network)
    }

    /// Adds WhatsApp.
    #[must_use]
    pub fn whatsapp(self) -> Self {
        self.network(Network::WhatsApp)
    }

    /// Adds Telegram.
    #[must_use]
    pub fn telegram(self) -> Self {
        self.network(Network::Telegram)
    }

    /// Adds Facebook.
    #[must_use]
    pub fn facebook(self) -> Self {
        self.network(Network::Facebook)
    }

    /// Adds X, formerly Twitter.
    #[must_use]
    pub fn x(self) -> Self {
        self.network(Network::X)
    }

    /// Adds LinkedIn.
    #[must_use]
    pub fn linkedin(self) -> Self {
        self.network(Network::LinkedIn)
    }

    /// Adds Reddit.
    #[must_use]
    pub fn reddit(self) -> Self {
        self.network(Network::Reddit)
    }

    /// Adds email.
    #[must_use]
    pub fn email(self) -> Self {
        self.network(Network::Email)
    }

    /// Sets the `class` of the links [`html`](Self::html) writes, such as `"btn btn-sm"`.
    #[must_use]
    pub fn class(mut self, class: impl Into<String>) -> Self {
        self.class = class.into();
        self
    }

    /// The page's URL, as it goes into every link.
    #[must_use]
    pub fn url(&self) -> &str {
        &self.page
    }

    /// One link per network, in the order the networks were added.
    #[must_use]
    pub fn links(&self) -> Vec<ShareLink> {
        self.networks
            .iter()
            .map(|&network| ShareLink {
                network,
                url: network.share_url(&self.page, &self.text),
            })
            .collect()
    }

    /// One `<a>` per network, each on its own line. They open in a new tab, except the email one,
    /// which opens the mail app:
    ///
    /// ```html
    /// <a href="https://wa.me/?text=..." class="share-link" data-network="whatsapp" target="_blank" rel="noopener noreferrer">WhatsApp</a>
    /// ```
    ///
    /// Every value is escaped. Style a network's link with `[data-network="whatsapp"]`, or set
    /// the class with [`class`](Self::class).
    pub fn html(&self) -> Html {
        let class = escape_html(&self.class);
        let anchors: Vec<String> = self
            .links()
            .into_iter()
            .map(|link| {
                let new_tab = if link.network.opens_a_page() {
                    r#" target="_blank" rel="noopener noreferrer""#
                } else {
                    ""
                };
                format!(
                    r#"<a href="{href}" class="{class}" data-network="{network}"{new_tab}>{label}</a>"#,
                    href = escape_html(&link.url),
                    network = link.network.name(),
                    label = escape_html(link.network.label()),
                )
            })
            .collect();

        Html::raw(anchors.join("\n"))
    }
}

fn page_url(url: &str) -> Result<String, ShareError> {
    if url.len() > Share::MAX_URL_LENGTH {
        return Err(ShareError::UrlTooLong {
            max: Share::MAX_URL_LENGTH,
        });
    }

    let parsed = Url::parse(url).map_err(|error| ShareError::InvalidUrl {
        reason: error.to_string(),
    })?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(ShareError::UnsupportedScheme {
            scheme: parsed.scheme().to_owned(),
        });
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(ShareError::CredentialsInUrl);
    }

    Ok(parsed.into())
}

fn escape_html(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#039;"),
            other => escaped.push(other),
        }
    }
    escaped
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = "https://venis.app/e/abc123?ref=a&b=c#top";
    const ENCODED_PAGE: &str = "https%3A%2F%2Fvenis.app%2Fe%2Fabc123%3Fref%3Da%26b%3Dc%23top";
    const TEXT: &str = "Café & pastel #1";
    const ENCODED_TEXT: &str = "Caf%C3%A9%20%26%20pastel%20%231";

    fn url_for(network: Network) -> String {
        Share::page(PAGE, TEXT).unwrap().network(network).links()[0]
            .url
            .clone()
    }

    #[test]
    fn every_network_encodes_spaces_accents_ampersands_and_hashes() {
        assert_eq!(
            url_for(Network::WhatsApp),
            format!("https://wa.me/?text={ENCODED_TEXT}%20{ENCODED_PAGE}")
        );
        assert_eq!(
            url_for(Network::Telegram),
            format!("https://t.me/share/url?url={ENCODED_PAGE}&text={ENCODED_TEXT}")
        );
        assert_eq!(
            url_for(Network::Facebook),
            format!("https://www.facebook.com/sharer/sharer.php?u={ENCODED_PAGE}")
        );
        assert_eq!(
            url_for(Network::X),
            format!("https://x.com/intent/tweet?url={ENCODED_PAGE}&text={ENCODED_TEXT}")
        );
        assert_eq!(
            url_for(Network::LinkedIn),
            format!("https://www.linkedin.com/sharing/share-offsite/?url={ENCODED_PAGE}")
        );
        assert_eq!(
            url_for(Network::Reddit),
            format!("https://www.reddit.com/submit?url={ENCODED_PAGE}&title={ENCODED_TEXT}")
        );
        assert_eq!(
            url_for(Network::Email),
            format!("mailto:?subject={ENCODED_TEXT}&body={ENCODED_PAGE}")
        );
    }

    #[test]
    fn an_empty_text_is_left_out() {
        let links = Share::page("https://venis.app/e/1", "")
            .unwrap()
            .whatsapp()
            .x()
            .email()
            .links();

        let urls: Vec<&str> = links.iter().map(|link| link.url.as_str()).collect();
        assert_eq!(
            urls,
            [
                "https://wa.me/?text=https%3A%2F%2Fvenis.app%2Fe%2F1",
                "https://x.com/intent/tweet?url=https%3A%2F%2Fvenis.app%2Fe%2F1",
                "mailto:?body=https%3A%2F%2Fvenis.app%2Fe%2F1",
            ]
        );
    }

    #[test]
    fn non_http_urls_are_rejected() {
        for url in [
            "javascript:alert(1)",
            "JavaScript:alert(1)",
            "data:text/html,<script>alert(1)</script>",
            "ftp://venis.app/file",
            "mailto:someone@example.com",
        ] {
            assert!(
                matches!(
                    Share::page(url, ""),
                    Err(ShareError::UnsupportedScheme { .. })
                ),
                "{url} was accepted"
            );
        }
    }

    #[test]
    fn relative_and_malformed_urls_are_rejected() {
        for url in ["/e/abc123", "", "https://", "not a url"] {
            assert!(
                matches!(Share::page(url, ""), Err(ShareError::InvalidUrl { .. })),
                "{url} was accepted"
            );
        }
    }

    #[test]
    fn urls_with_credentials_are_rejected() {
        assert!(matches!(
            Share::page("https://admin:secret@venis.app/", ""),
            Err(ShareError::CredentialsInUrl)
        ));
    }

    #[test]
    fn errors_do_not_repeat_the_url_or_text() {
        let error = Share::page("https://user:hunter2@venis.app/", "").unwrap_err();
        assert!(!error.to_string().contains("hunter2"));

        let error = Share::page("https://venis.app/", "x".repeat(2000)).unwrap_err();
        assert_eq!(
            error.to_string(),
            "the share text is longer than 1024 bytes"
        );
    }

    #[test]
    fn oversized_input_is_rejected() {
        let long_url = format!("https://venis.app/{}", "a".repeat(Share::MAX_URL_LENGTH));
        assert!(matches!(
            Share::page(long_url, ""),
            Err(ShareError::UrlTooLong { max: 2048 })
        ));
        assert!(matches!(
            Share::page(PAGE, "a".repeat(Share::MAX_TEXT_LENGTH + 1)),
            Err(ShareError::TextTooLong { max: 1024 })
        ));
        assert!(Share::page(PAGE, "a".repeat(Share::MAX_TEXT_LENGTH)).is_ok());
    }

    #[test]
    fn a_network_added_twice_keeps_its_first_position() {
        let networks: Vec<Network> = Share::page(PAGE, "")
            .unwrap()
            .x()
            .email()
            .x()
            .links()
            .into_iter()
            .map(|link| link.network)
            .collect();

        assert_eq!(networks, [Network::X, Network::Email]);
    }

    #[test]
    fn links_serialize_as_network_and_url() {
        let links = Share::page("https://venis.app/", "")
            .unwrap()
            .linkedin()
            .links();

        assert_eq!(
            serde_json::to_value(&links).unwrap(),
            serde_json::json!([{
                "network": "linkedin",
                "url": "https://www.linkedin.com/sharing/share-offsite/?url=https%3A%2F%2Fvenis.app%2F",
            }])
        );
    }

    #[test]
    fn network_names_parse_ignoring_case_and_reject_unknown_ones() {
        for &network in Network::ALL {
            assert_eq!(network.name().parse::<Network>().unwrap(), network);
            assert_eq!(network.label().parse::<Network>().unwrap(), network);
        }
        assert!(matches!(
            "myspace".parse::<Network>(),
            Err(ShareError::UnknownNetwork { name }) if name == "myspace"
        ));
    }

    #[test]
    fn escapes_markup_and_quotes() {
        assert_eq!(
            escape_html(r#"<a href="x">Tom & Jerry's</a>"#),
            "&lt;a href=&quot;x&quot;&gt;Tom &amp; Jerry&#039;s&lt;/a&gt;"
        );
    }
}
