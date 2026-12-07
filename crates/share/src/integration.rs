use laravel::http::Request;

use crate::error::ShareError;
use crate::share::Share;

impl Share {
    /// Starts share links for the page the request asked for: its full URL, query string
    /// included, as [`Request::full_url`] gives it.
    ///
    /// ```ignore
    /// use laravel::inertia::{self, Page, props};
    /// use laravel::prelude::*;
    /// use laravel_share::Share;
    ///
    /// pub async fn show(request: Request) -> laravel::Result<Page> {
    ///     let share = Share::current_page(&request, "Te invito a mi cumpleaños")?
    ///         .whatsapp()
    ///         .email()
    ///         .links();
    ///
    ///     Ok(inertia::render("Events/Show", props! { share }))
    /// }
    /// ```
    ///
    /// # Errors
    ///
    /// Fails as [`page`](Self::page) does, such as when the URL is longer than
    /// [`MAX_URL_LENGTH`](Self::MAX_URL_LENGTH).
    pub fn current_page(request: &Request, text: impl Into<String>) -> Result<Self, ShareError> {
        Self::page(request.full_url(), text)
    }
}

#[cfg(feature = "minijinja")]
pub(crate) fn add_share_links_function(
    environment: &mut laravel::view::minijinja::Environment<'static>,
    default_networks: crate::Networks,
) {
    use laravel::view::minijinja::{Error, ErrorKind, Value};

    environment.add_function(
        "share_links",
        move |url: String, text: String, networks: Option<Vec<String>>| {
            let networks = match networks {
                Some(names) => names.join(",").parse(),
                None => Ok(default_networks.clone()),
            };
            networks
                .and_then(|networks| {
                    Share::page(url, text).map(|share| share.networks(networks.iter()))
                })
                .map(|share| Value::from_safe_string(share.html().into_string()))
                .map_err(|error| Error::new(ErrorKind::InvalidOperation, error.to_string()))
        },
    );
}
