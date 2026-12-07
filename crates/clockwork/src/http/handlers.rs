use laravel::http::Json;
use laravel::http::middleware::{PreventRequestForgery, Throttle};
use laravel::routing::{Params, Router};
use serde_json::Value;

use crate::http::authentication::{authenticate, require_clockwork_token};
use crate::id::RequestId;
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
            route.get("/{id}/next/{count?}", show_next_requests);
            route.get("/{id}/previous/{count?}", show_previous_requests);
        });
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
    let store = RequestStore::open()?;
    let latest = store
        .ids()
        .await?
        .pop()
        .ok_or_else(|| laravel::abort(404))?;
    store
        .find(&latest)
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
