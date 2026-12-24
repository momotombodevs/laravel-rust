use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;

use crate::config::MobilePassConfig;

laravel::db::migrations!(fn migrations = "database/migrations");

/// Registers the package with a Laravel application: the `MOBILE_PASS_*` settings, the wallet
/// services, the Apple Wallet web service under `/mobile-pass/v1`, and the
/// `mobile_pass_passes` and `mobile_pass_apple_registrations` migrations.
///
/// ```no_run
/// use laravel::Application;
/// use laravel_mobile_pass::MobilePassServiceProvider;
///
/// let app = Application::configure().with_providers(|providers| {
///     providers.add(MobilePassServiceProvider);
/// });
/// # let _ = app;
/// ```
#[derive(Debug, Clone, Copy, Default)]
pub struct MobilePassServiceProvider;

impl ServiceProvider for MobilePassServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        app.discover(env!("CARGO_CRATE_NAME"));
        let throttle_per_minute = app
            .config()
            .section::<MobilePassConfig>()
            .throttle_per_minute;
        app.routing()
            .routes(move |route| crate::http::routes(route, throttle_per_minute));
        app.migrations().add(migrations());
    }
}
