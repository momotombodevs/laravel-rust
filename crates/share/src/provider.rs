use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;

/// Loads the `SHARE_*` settings and adds the `share_links` function to MiniJinja views.
///
/// ```no_run
/// use laravel::Application;
/// use laravel_share::ShareServiceProvider;
///
/// let app = Application::configure().with_providers(|providers| {
///     providers.add(ShareServiceProvider);
/// });
/// # let _ = app;
/// ```
///
/// [`Share`](crate::Share) works without it.
#[derive(Debug, Clone, Copy, Default)]
pub struct ShareServiceProvider;

impl ServiceProvider for ShareServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    #[cfg(feature = "minijinja")]
    fn register(&self, app: &mut Registrar) {
        let default_networks = app
            .config()
            .section::<crate::ShareConfig>()
            .default_networks
            .clone();
        app.views().minijinja(move |environment| {
            crate::integration::add_share_links_function(environment, default_networks.clone());
        });
    }

    #[cfg(not(feature = "minijinja"))]
    fn register(&self, _app: &mut Registrar) {}
}
