use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;

/// Registers the package's configuration with a Laravel application.
///
/// ```ignore
/// Application::configure()
///     .with_providers(|providers| {
///         providers.add(laravel_pdf_merger::PdfMergerServiceProvider);
///     })
/// ```
///
/// The merger works without it; the provider only loads the `PDF_MERGER_*` settings.
#[derive(Debug, Clone, Copy, Default)]
pub struct PdfMergerServiceProvider;

impl ServiceProvider for PdfMergerServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        // Load every `#[derive(Section)]` struct in this crate.
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        app.discover(env!("CARGO_CRATE_NAME"));
    }
}
