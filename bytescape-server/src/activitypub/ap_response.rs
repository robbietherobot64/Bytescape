//! Helper for returning ActivityPub responses with the correct Content-Type.
//! All AP endpoints must use `application/activity+json` (not `application/json`)
//! or remote servers like GoToSocial will reject the response.

use axum::response::{IntoResponse, Response};
use axum::body::Body;
use axum::http::{header, HeaderValue};

/// Wrap a serde_json::Value in a response with Content-Type: application/activity+json.
pub fn ap_json(value: &serde_json::Value) -> Response {
    let body = serde_json::to_string(value).unwrap_or_default();
    let mut resp = Response::new(Body::from(body));
    resp.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/activity+json; charset=utf-8"),
    );
    resp
}