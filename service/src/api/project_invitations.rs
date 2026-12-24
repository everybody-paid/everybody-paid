//! Inviting another company to a project.

use axum::extract::{Path, State};
use rusqlite::params;
use serde::Deserialize;

use super::{
    error::{bad, email, not_allowed, Answer, Body},
    invitations, projects,
    session::Session,
    Shared,
};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Invite {
    email: String,
    role: String,
    #[serde(default)]
    message: String,
    draft_id: Option<String>,
}

pub async fn create(
    State(app): State<Shared>,
    session: Session,
    Path(id): Path<String>,
    Body(body): Body<Invite>,
) -> Answer {
    let (project, _) = projects::open(&app, &session, &id, None)?;
    let role = match body.role.as_str() {
        "contractor" => "contractor",
        "certifier" => "certifier",
        "adjudicator" => "adjudicator",
        _ => return Err(bad("role is contractor, certifier or adjudicator").field("role")),
    };
    let address = email(&body.email)?;
    let message: String = body.message.trim().chars().filter(|c| !c.is_control()).take(500).collect();
    // The company that invites: one of the user's that has a part here and that he prepares for.
    let company = projects::companies_of(&app, &session)?
        .into_iter()
        .find(|c| !project.roles(c).is_empty() && session.prepares(&app.store, c).is_ok())
        .ok_or_else(|| not_allowed("your role only reads"))?;
    if role == "adjudicator" && company != project.client_now() {
        return Err(not_allowed("only the client invites adjudicators"));
    }
    if let Some(draft) = &body.draft_id {
        if !project.drafts.iter().any(|d| d.id == *draft && project.draft_visible(d, &company)) {
            return Err(super::error::not_found("there is no such draft"));
        }
    }
    let answer = invitations::create(
        &app,
        &session,
        &invitations::New {
            kind: "project",
            email: address,
            company,
            project: Some(id),
            role,
            draft: body.draft_id.clone(),
            message,
        },
    )?;
    if let (Some(draft), Some(invitation)) = (&body.draft_id, answer.0["id"].as_str()) {
        let key = match role {
            "contractor" => "$.payeeInvitationId",
            "certifier" => "$.certifierInvitationId",
            _ => return Ok(answer),
        };
        app.store.db.lock().execute(
            "UPDATE lot_drafts SET json=json_set(json, ?2, ?3), version=version+1 WHERE id=?1",
            params![draft, key, invitation],
        )?;
    }
    Ok(answer)
}
