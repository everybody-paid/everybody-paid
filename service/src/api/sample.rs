//! `GET /v1/sample` and `POST /v1/sample/pay`: the press of the front page. No sign-in; testnet only.

use axum::{extract::State, Extension, Json};
use serde_json::json;

use super::{
    error::{slow_down, Answer},
    guard::Origin,
    Shared,
};
use crate::sample::Press;

pub async fn one(State(app): State<Shared>) -> Answer {
    Ok(Json(app.sample.view(&app.store)?))
}

pub async fn pay(State(app): State<Shared>, Extension(from): Extension<Origin>) -> Answer {
    let began = std::time::Instant::now();
    let mut paid = match app.sample.press(&app.sponsor, &app.store, from.0).await? {
        Press::Paid(paid) => paid,
        Press::Preparing => {
            let message = "the next payment is being prepared, try again in half a minute";
            return Err(slow_down(message).code("sample_preparing"));
        }
        // Their own codes, so that the app shows these sentences and not its "wait a moment".
        Press::Enough => {
            let message = "Twenty test payments a day from one address is the most.";
            return Err(slow_down(message).code("sample_enough"));
        }
        Press::Spent => {
            let message = "Today's test payments are used up. More after 00:00 UTC.";
            return Err(slow_down(message).code("sample_spent"));
        }
    };
    paid["milliseconds"] = json!(u64::try_from(began.elapsed().as_millis()).unwrap_or(0));
    app.wake.notify_one();
    Ok(Json(paid))
}
