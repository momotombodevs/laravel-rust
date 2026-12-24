use std::fmt;
use std::str::FromStr;

use laravel::config::Section;

use crate::error::ShareError;
use crate::network::Network;

/// The package's settings, read from environment variables.
///
/// Read it with `laravel::config().section::<ShareConfig>()`. Applications can override it in
/// their `with_config` callback:
/// `config.section_mut::<ShareConfig>().default_networks = "whatsapp,email".parse().expect("known networks");`
#[derive(Debug, Clone, Section)]
#[non_exhaustive]
pub struct ShareConfig {
    /// The networks `share_links` uses in views when it is given none. An unknown name stops the
    /// application from starting.
    #[env("SHARE_DEFAULT_NETWORKS")]
    pub default_networks: Networks,
}

/// A list of networks without repeats, read from comma-separated names such as
/// `"whatsapp, telegram, x"`.
///
/// ```
/// use laravel_share::{Network, Networks};
///
/// let networks: Networks = "whatsapp, X".parse()?;
/// assert_eq!(networks.as_slice(), [Network::WhatsApp, Network::X]);
/// assert!("whatsapp,myspace".parse::<Networks>().is_err());
/// # Ok::<(), laravel_share::ShareError>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Networks(Vec<Network>);

impl Networks {
    /// The networks, in order.
    #[must_use]
    pub fn as_slice(&self) -> &[Network] {
        &self.0
    }

    /// The networks, in order.
    pub fn iter(&self) -> impl Iterator<Item = Network> + '_ {
        self.0.iter().copied()
    }
}

/// WhatsApp, Telegram, Facebook, X and email.
impl Default for Networks {
    fn default() -> Self {
        Self(vec![
            Network::WhatsApp,
            Network::Telegram,
            Network::Facebook,
            Network::X,
            Network::Email,
        ])
    }
}

/// Reads comma-separated names. Blank entries are skipped and a repeated name keeps its first
/// position. Any unknown name, or a list without names, is an error.
impl FromStr for Networks {
    type Err = ShareError;

    fn from_str(list: &str) -> Result<Self, Self::Err> {
        let mut networks = Vec::new();
        for name in list.split(',').filter(|name| !name.trim().is_empty()) {
            let network = name.parse()?;
            if !networks.contains(&network) {
                networks.push(network);
            }
        }

        if networks.is_empty() {
            return Err(ShareError::NoNetworks);
        }
        Ok(Self(networks))
    }
}

/// Writes the names separated by commas, as [`FromStr`] reads them.
impl fmt::Display for Networks {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let names: Vec<&str> = self.iter().map(Network::name).collect();
        f.write_str(&names.join(","))
    }
}
