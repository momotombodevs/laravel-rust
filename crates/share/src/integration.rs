use laravel::http::Request;

use crate::error::ShareError;
use crate::share::Share;

impl Share {
    /// Starts share links for the page the request asked for: its full URL, query string
    /// included, as [`Request::full_url`] gives it. The query string is left out when it makes the
    /// URL longer than [`MAX_URL_LENGTH`](Self::MAX_URL_LENGTH), so a visitor can't make the page
    /// fail by adding to it.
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
    /// [`MAX_URL_LENGTH`](Self::MAX_URL_LENGTH) without its query string.
    pub fn current_page(request: &Request, text: impl Into<String>) -> Result<Self, ShareError> {
        let url = request.full_url();
        let url = match url.split_once('?') {
            Some((without_query, _)) if url.len() > Self::MAX_URL_LENGTH => without_query,
            _ => &url,
        };
        Self::page(url, text)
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
