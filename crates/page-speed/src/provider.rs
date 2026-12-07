use laravel::config::{Config, Env};
use laravel::foundation::ServiceProvider;

/// Registers the package's configuration with a Laravel application.
///
/// ```ignore
/// Application::configure()
///     .with_providers(|providers| {
///         providers.add(laravel_page_speed::PageSpeedServiceProvider);
///     })
/// ```
///
/// The provider only loads the `PAGE_SPEED_*` settings. The middleware run only where the
/// application adds them; without the provider they use the default settings.
#[derive(Debug, Clone, Copy, Default)]
pub struct PageSpeedServiceProvider;

impl ServiceProvider for PageSpeedServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }
}
