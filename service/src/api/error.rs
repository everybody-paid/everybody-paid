//! `{"error":{"code":...,"message":...,"field":...}}`. What went wrong inside is logged, not sent.

use axum::{
    extract::{rejection::JsonRejection, FromRequest, Request},
    http::{header::RETRY_AFTER, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};

use crate::{sponsor::Denied, tx::Refused};

#[derive(Debug)]
pub struct ApiError {
    pub status: StatusCode,
    pub code: &'static str,
    pub message: String,
    pub field: Option<&'static str>,
}

pub type Result<T> = std::result::Result<T, ApiError>;
pub type Answer = Result<Json<Value>>;

macro_rules! errors {
    ($($name:ident $status:ident $code:literal;)*) => {$(
        pub fn $name(message: impl Into<String>) -> ApiError {
            ApiError { status: StatusCode::$status, code: $code, message: message.into(), field: None }
        }
    )*};
}

errors! {
    bad BAD_REQUEST "bad_request";
    sign_in UNAUTHORIZED "sign_in";
    not_allowed FORBIDDEN "not_allowed";
    not_found NOT_FOUND "not_found";
    changed CONFLICT "changed";
    exists CONFLICT "exists";
    mismatch CONFLICT "mismatch";
    incomplete CONFLICT "incomplete";
    expired GONE "expired";
    used GONE "used";
    revoked GONE "revoked";
    too_large PAYLOAD_TOO_LARGE "too_large";
    wrong_type UNSUPPORTED_MEDIA_TYPE "wrong_type";
    slow_down TOO_MANY_REQUESTS "slow_down";
    network BAD_GATEWAY "network";
    full INSUFFICIENT_STORAGE "full";
}

impl ApiError {
    pub fn field(mut self, field: &'static str) -> Self {
        self.field = Some(field);
        self
    }

    pub fn code(mut self, code: &'static str) -> Self {
        self.code = code;
        self
    }
}

impl From<anyhow::Error> for ApiError {
    fn from(error: anyhow::Error) -> Self {
        if let Some(denied) = error.downcast_ref::<Denied>() {
            return not_allowed(denied.message.clone()).code(denied.code);
        }
        if error.downcast_ref::<Refused>().is_some() {
            return mismatch(error.to_string()).code("refused");
        }
        crate::log::problem("request", &format!("{error:#}"));
        network("Stellar's test network or our store did not answer. Nothing was changed; try again.")
    }
}

impl From<rusqlite::Error> for ApiError {
    fn from(error: rusqlite::Error) -> Self {
        anyhow::Error::from(error).into()
    }
}

impl From<serde_json::Error> for ApiError {
    fn from(error: serde_json::Error) -> Self {
        anyhow::Error::from(error).into()
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let mut body = json!({"error": {"code": self.code, "message": self.message}});
        if let Some(field) = self.field {
            body["error"]["field"] = json!(field);
        }
        let mut response = (self.status, Json(body)).into_response();
        if self.status == StatusCode::TOO_MANY_REQUESTS {
            response.headers_mut().insert(RETRY_AFTER, 60.into());
        }
        response
    }
}

/// `Json` whose refusals have the shape of every other error.
pub struct Body<T>(pub T);

impl<T: DeserializeOwned, S: Send + Sync> FromRequest<S> for Body<T> {
    type Rejection = ApiError;

    async fn from_request(request: Request, state: &S) -> Result<Self> {
        match Json::<T>::from_request(request, state).await {
            Ok(Json(value)) => Ok(Body(value)),
            Err(JsonRejection::BytesRejection(_)) => Err(too_large("that is too much at once")),
            Err(_) => Err(bad("the request is not the JSON this route expects")),
        }
    }
}

/// A trimmed text of 1 to `max` characters without control characters.
pub fn text(value: &str, field: &'static str, max: usize) -> Result<String> {
    let value = value.trim();
    // No line breaks either: names go into mail, where a new line reads as a message of ours.
    let odd = |c: char| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}');
    if value.is_empty() || value.chars().count() > max || value.chars().any(odd) {
        return Err(bad(format!("{field} needs 1 to {max} characters")).field(field));
    }
    Ok(value.to_string())
}

/// An address for mail, lower case. Only the shape is checked; the code sent there proves the rest.
pub fn email(value: &str) -> Result<String> {
    let value = value.trim().to_lowercase();
    let wrong = || bad("that is not a mail address").field("email");
    let (local, domain) = value.split_once('@').ok_or_else(wrong)?;
    let odd = |c: char| c.is_whitespace() || c.is_control() || "<>,;:\"()[]\\".contains(c);
    if local.is_empty() || !domain.contains('.') || domain.ends_with('.') || domain.contains('@') {
        return Err(wrong());
    }
    if value.len() > 254 || value.chars().any(odd) {
        return Err(wrong());
    }
    Ok(value)
}
