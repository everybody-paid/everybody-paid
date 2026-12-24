//! `GET /v1/sample` and `POST /v1/sample/pay`: the press of the front page. No sign-in; testnet only.

use axum::{extract::State, Json};
use serde_json::json;

use super::{
    error::{slow_down, Answer},
    Shared,
};

pub async fn one(State(app): State<Shared>) -> Answer {
    Ok(Json(app.sample.view(&app.store)?))
}

pub async fn pay(State(app): State<Shared>) -> Answer {
    let began = std::time::Instant::now();
    let Some(mut paid) = app.sample.press(&app.sponsor, &app.store).await? else {
        return Err(slow_down("the next payment is being prepared, try again in half a minute"));
    };
    paid["milliseconds"] = json!(u64::try_from(began.elapsed().as_millis()).unwrap_or(0));
    app.wake.notify_one();
    Ok(Json(paid))
}
