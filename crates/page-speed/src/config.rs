use laravel::config::Section;

use crate::paths::SkipPaths;

/// The package's settings, read from environment variables.
///
/// Applications can override any field in their `with_config` callback:
/// `config.section_mut::<PageSpeedConfig>().enable = false;`
#[derive(Debug, Clone, Section)]
#[non_exhaustive]
pub struct PageSpeedConfig {
    /// Whether the middleware change responses at all. Turn it off locally to debug the markup
    /// your views render.
    #[env("PAGE_SPEED_ENABLE", default = true)]
    pub enable: bool,

    /// The largest response body, in bytes, that is optimized. Larger responses are sent as they
    /// are, without being read into memory.
    #[env("PAGE_SPEED_MAX_BYTES", default = 2_097_152)]
    pub max_bytes: usize,

    /// Request paths whose responses are never changed, such as `admin/*`.
    #[env("PAGE_SPEED_SKIP")]
    pub skip: SkipPaths,
}
