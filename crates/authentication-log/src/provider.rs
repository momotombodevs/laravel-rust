use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;

use crate::notifications::AuthenticationLogRecipients;

laravel::db::migrations!(fn migrations = "database/migrations");

/// Registers the package with a Laravel application: the `AUTHENTICATION_LOG_*` settings, the
/// `authentication_log_entries` migration, and the `authentication-log:purge` command.
///
/// ```ignore
/// Application::configure()
///     .with_providers(|providers| {
///         providers.add(laravel_authentication_log::AuthenticationLogServiceProvider);
///     })
/// ```
///
/// It also registers an [`AuthenticationLogRecipients`] that finds nobody, so no notification
/// is sent until the application registers its own.
#[derive(Debug, Clone, Copy, Default)]
pub struct AuthenticationLogServiceProvider;

impl ServiceProvider for AuthenticationLogServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        app.instance(AuthenticationLogRecipients::default());
        app.migrations().add(migrations());
        app.discover(env!("CARGO_CRATE_NAME"));
    }
}
