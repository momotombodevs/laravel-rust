use laravel::config::{Config, Env};
use laravel::container::{Container, Registrar};
use laravel::foundation::ServiceProvider;

use crate::config::{Activation, ClockworkConfig};
use crate::http::handlers::routes;
use crate::http::middleware::record_clockwork_request;
use crate::logging::ClockworkLogLayer;

/// Registers Clockwork with a Laravel application.
///
/// ```no_run
/// use laravel::Application;
/// use laravel_clockwork::ClockworkServiceProvider;
///
/// let app = Application::configure().with_providers(|providers| {
///     providers.add(ClockworkServiceProvider);
/// });
/// # let _ = app;
/// ```
///
/// While Clockwork is [disabled](ClockworkConfig::is_enabled), the provider registers only the
/// `clockwork:clean` command: no middleware, no log layer, no query listener, and no
/// `/__clockwork` routes.
#[derive(Debug, Clone, Copy, Default)]
pub struct ClockworkServiceProvider;

impl ServiceProvider for ClockworkServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
        config
            .section_mut::<ClockworkConfig>()
            .resolve_password(env);
    }

    fn register(&self, app: &mut Registrar) {
        app.discover(env!("CARGO_CRATE_NAME"));

        if !ClockworkConfig::is_enabled(app.config()) {
            return;
        }

        app.middleware().append(record_clockwork_request);
        app.routing().web(routes);
        app.logging().layer(ClockworkLogLayer);
    }

    async fn boot(&self, app: &Container) -> laravel::Result<()> {
        match ClockworkConfig::activation(app.config()) {
            Activation::Off => {}
            Activation::RefusedInProduction => tracing::warn!(
                "Clockwork is enabled but stays off because APP_ENV is production; \
                 set CLOCKWORK_ALLOW_PRODUCTION=true to override"
            ),
            Activation::NeedsEnable => tracing::warn!(
                "Clockwork stays off because APP_ENV isn't a development environment; \
                 set CLOCKWORK_ENABLE=true to turn it on"
            ),
            Activation::On => {
                app.config().section::<ClockworkConfig>().validate()?;

                #[cfg(feature = "database")]
                app.resolve::<laravel::db::DatabaseManager>()
                    .await?
                    .listen(crate::queries::record_query);
            }
        }

        Ok(())
    }
}
