use laravel::config::{Config, Env};
use laravel::container::Container;
use laravel::foundation::ServiceProvider;

use crate::config::TranslatableTablesConfig;

/// Loads the `TRANSLATABLE_TABLES_*` settings into a Laravel application, and stops the
/// application from starting when they are inconsistent.
///
/// ```no_run
/// use laravel::Application;
/// use laravel_translatable_tables::TranslatableTablesServiceProvider;
///
/// let app = Application::configure().with_providers(|providers| {
///     providers.add(TranslatableTablesServiceProvider);
/// });
/// # let _ = app;
/// ```
#[derive(Debug, Clone, Copy, Default)]
pub struct TranslatableTablesServiceProvider;

impl ServiceProvider for TranslatableTablesServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    async fn boot(&self, app: &Container) -> laravel::Result<()> {
        app.config()
            .section::<TranslatableTablesConfig>()
            .locales()?;
        Ok(())
    }
}
