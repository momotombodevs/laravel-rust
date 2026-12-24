use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;

/// Registers the package's configuration with a Laravel application.
///
/// ```no_run
/// use laravel::Application;
/// use laravel_pdfmerger::PdfMergerServiceProvider;
///
/// let app = Application::configure().with_providers(|providers| {
///     providers.add(PdfMergerServiceProvider);
/// });
/// # let _ = app;
/// ```
///
/// The merger works without it; the provider only loads the `PDF_MERGER_*` settings.
#[derive(Debug, Clone, Copy, Default)]
pub struct PdfMergerServiceProvider;

impl ServiceProvider for PdfMergerServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        app.discover(env!("CARGO_CRATE_NAME"));
    }
}
