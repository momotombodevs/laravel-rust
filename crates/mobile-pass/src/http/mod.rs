mod apple_web_service;

use laravel::http::middleware::{LimitBody, LimitUploads, Throttle};
use laravel::routing::Router;

pub use self::apple_web_service::{
    latest_pass, log, register_device, unregister_device, updatable_passes,
};
use crate::apple::WEB_SERVICE_PREFIX;

const MAX_BODY_BYTES: usize = 16 * 1024;
const THROTTLE_BUCKET: &str = "mobile-pass";

pub(crate) fn routes(route: &mut Router, throttle_per_minute: u32) {
    let mut group = route
        .prefix(WEB_SERVICE_PREFIX)
        .middleware(LimitBody::bytes(MAX_BODY_BYTES))
        .middleware(LimitUploads::bytes(MAX_BODY_BYTES));
    if throttle_per_minute > 0 {
        group = group.middleware(Throttle::per_minute(throttle_per_minute).bucket(THROTTLE_BUCKET));
    }
    group.group(|route| {
        let registration = "/v1/devices/{device}/registrations/{pass_type}/{serial}";
        route.post(registration, register_device);
        route.delete(registration, unregister_device);
        route.get(
            "/v1/devices/{device}/registrations/{pass_type}",
            updatable_passes,
        );
        route.get("/v1/passes/{pass_type}/{serial}", latest_pass);
        route.post("/v1/log", log);
    });
}
