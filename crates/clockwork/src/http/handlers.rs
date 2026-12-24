use laravel::axum::extract::Query;
use laravel::axum::http::Uri;
use laravel::http::middleware::{PreventRequestForgery, Throttle};
use laravel::http::{Json, Next, Request, Response, middleware};
use laravel::routing::{Params, Router};
use serde_json::Value;

use crate::http::authentication::{authenticate, require_clockwork_token};
use crate::id::RequestId;
use crate::metadata::REQUEST_TYPE;
use crate::storage::RequestStore;

const DEFAULT_COUNT: usize = 10;
const MAX_COUNT: usize = 100;

pub(crate) fn routes(route: &mut Router) {
    route
        .post("/__clockwork/auth", authenticate)
        .middleware(Throttle::per_minute(10))
        .without_middleware::<PreventRequestForgery>();
    route
        .prefix("/__clockwork")
        .middleware(require_clockwork_token)
        .group(|route| {
            route.get("/latest", show_latest_request);
            route.get("/{id}", show_request);
            route.get("/{id}/extended", show_extended_request);
            route
                .get("/{id}/next/{count?}", show_next_requests)
                .middleware(filter_by_type);
            route
                .get("/{id}/previous/{count?}", show_previous_requests)
                .middleware(filter_by_type);
        });
}

/// Answers an empty list when the `type[]` parameters leave out `request`, the only type this
/// package records. The extension polls for the other types: commands, queued jobs and tests.
#[middleware]
async fn filter_by_type(request: Request, next: Next) -> Response {
    if includes_requests(request.uri()) {
        next.run(request).await
    } else {
        Response::new(Json(Vec::<Value>::new()))
    }
}

fn includes_requests(uri: &Uri) -> bool {
    let Ok(Query(parameters)) = Query::<Vec<(String, String)>>::try_from_uri(uri) else {
        return true;
    };
    let types: Vec<&str> = parameters
        .iter()
        .filter(|(name, _)| name == "type" || name.starts_with("type["))
        .map(|(_, value)| value.as_str())
        .collect();
    // As in the PHP package, part of a type's name matches it.
    types.is_empty() || types.iter().any(|wanted| REQUEST_TYPE.contains(wanted))
}

/// `GET /__clockwork/{id}`: one recorded request, or `404`.
pub async fn show_request(Params(id): Params<RequestId>) -> laravel::Result<Json<Value>> {
    RequestStore::open()?
        .find(&id)
        .await?
        .map(Json)
        .ok_or_else(|| laravel::abort(404))
}

/// `GET /__clockwork/{id}/extended`: the same request; this package records no extended data.
pub async fn show_extended_request(params: Params<RequestId>) -> laravel::Result<Json<Value>> {
    show_request(params).await
}

/// `GET /__clockwork/latest`: the newest recorded request, or `404` when none is stored.
pub async fn show_latest_request() -> laravel::Result<Json<Value>> {
    RequestStore::open()?
        .latest()
        .await?
        .map(Json)
        .ok_or_else(|| laravel::abort(404))
}

/// `GET /__clockwork/{id}/next/{count?}`: up to `count` (10 by default, at most 100) requests
/// recorded after `id`, oldest first.
pub async fn show_next_requests(
    Params((id, count)): Params<(RequestId, Option<usize>)>,
) -> laravel::Result<Json<Vec<Value>>> {
    let store = RequestStore::open()?;
    let newer: Vec<RequestId> = store
        .ids()
        .await?
        .into_iter()
        .filter(|stored| *stored > id)
        .take(limit(count))
        .collect();
    Ok(Json(store.find_all(&newer).await?))
}

/// `GET /__clockwork/{id}/previous/{count?}`: up to `count` (10 by default, at most 100)
/// requests recorded before `id`, oldest first.
pub async fn show_previous_requests(
    Params((id, count)): Params<(RequestId, Option<usize>)>,
) -> laravel::Result<Json<Vec<Value>>> {
    let store = RequestStore::open()?;
    let mut older: Vec<RequestId> = store
        .ids()
        .await?
        .into_iter()
        .filter(|stored| *stored < id)
        .collect();
    let first_kept = older.len().saturating_sub(limit(count));
    let kept = older.split_off(first_kept);
    Ok(Json(store.find_all(&kept).await?))
}

fn limit(count: Option<usize>) -> usize {
    count.unwrap_or(DEFAULT_COUNT).min(MAX_COUNT)
}
