use axum::Json;
use axum::body::Bytes;
use axum::extract::{Path, State as Extract};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use folio_core::html::escape;
use folio_core::{ids, time};
use folio_protocol::api::{
    AcceptInvite, AcceptedInvite, CreatedInvite, InviteInfo, InviteSummary, LinkKind, NewInvite,
    Role, SessionResponse, User, WorkspaceRef, WorkspaceSummary,
};
use rusqlite::{Connection, OptionalExtension, params};

use crate::auth::{
    MaybeSession, Session, create_session, give_session, random_hex, role_from, secret_hash,
};
use crate::error::JsonBody;
use crate::people::{self, Pass};
use crate::workspaces::{add_member, require, role_of};
use crate::{ApiError, AppState, Error, accounts, web};

pub const DEFAULT_DAYS: u32 = 7;
pub const MAX_DAYS: u32 = 30;
pub const MAX_USES: u32 = 100;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invite {
    pub id: String,
    pub workspace: Option<WorkspaceRef>,
    pub role: Option<Role>,
    pub invited_by: Option<User>,
    pub created_at: i64,
    pub expires_at: i64,
    pub uses_left: u32,
}

pub fn create(
    conn: &Connection,
    workspace: Option<(&str, Role)>,
    created_by: Option<&str>,
    uses: u32,
    days: u32,
) -> rusqlite::Result<(String, String, i64)> {
    let id = ids::new_id();
    let code = random_hex(16);
    let now = time::now_ms();
    let expires_at = now + i64::from(days) * 86_400_000;
    conn.execute(
        "DELETE FROM invites WHERE expires_at <= ?1 OR uses_left <= 0",
        [now],
    )?;
    conn.execute(
        "INSERT INTO invites (id, code_hash, workspace_id, role, created_by, created_at, expires_at, uses_left)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            id,
            secret_hash(&code),
            workspace.map(|w| w.0),
            workspace.map(|w| w.1.as_str()),
            created_by,
            now,
            expires_at,
            uses,
        ],
    )?;
    Ok((id, code, expires_at))
}

const INVITE_COLUMNS: &str = "i.id, w.id, w.name, i.role, u.id, u.username, u.name,
    i.created_at, i.expires_at, i.uses_left
    FROM invites i LEFT JOIN workspaces w ON w.id = i.workspace_id
    LEFT JOIN users u ON u.id = i.created_by";

fn invite_from(row: &rusqlite::Row<'_>) -> rusqlite::Result<Invite> {
    let workspace = match row.get::<_, Option<String>>(1)? {
        Some(id) => Some(WorkspaceRef {
            id,
            name: row.get(2)?,
        }),
        None => None,
    };
    let invited_by = match row.get::<_, Option<String>>(4)? {
        Some(id) => Some(User {
            id,
            username: row.get(5)?,
            name: row.get(6)?,
        }),
        None => None,
    };
    Ok(Invite {
        id: row.get(0)?,
        workspace,
        role: row.get::<_, Option<String>>(3)?.as_deref().map(role_from),
        invited_by,
        created_at: row.get(7)?,
        expires_at: row.get(8)?,
        uses_left: row.get(9)?,
    })
}

pub fn find_valid(conn: &Connection, code: &str) -> rusqlite::Result<Option<Invite>> {
    conn.query_row(
        &format!(
            "SELECT {INVITE_COLUMNS} WHERE i.code_hash = ?1 AND i.uses_left > 0 AND i.expires_at > ?2"
        ),
        params![secret_hash(code), time::now_ms()],
        invite_from,
    )
    .optional()
}

pub fn active_for(conn: &Connection, workspace: &str) -> rusqlite::Result<Vec<Invite>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {INVITE_COLUMNS} WHERE i.workspace_id = ?1 AND i.uses_left > 0 AND i.expires_at > ?2
         ORDER BY i.created_at DESC"
    ))?;
    stmt.query_map(params![workspace, time::now_ms()], invite_from)?
        .collect()
}

fn use_once(conn: &Connection, id: &str) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE invites SET uses_left = uses_left - 1 WHERE id = ?1",
        [id],
    )?;
    conn.execute("DELETE FROM invites WHERE id = ?1 AND uses_left <= 0", [id])?;
    Ok(())
}

pub fn invite_url(state: &AppState, code: &str) -> String {
    state.link(&format!("/invite/{code}"))
}

fn invite_gone() -> ApiError {
    ApiError::not_found(
        "invite-not-found",
        "This link has expired or has already been used. Ask for a new one.",
    )
}

pub async fn create_invite(
    Extract(state): Extract<AppState>,
    session: Session,
    Path(workspace): Path<String>,
    JsonBody(req): JsonBody<NewInvite>,
) -> Result<(StatusCode, Json<CreatedInvite>), ApiError> {
    if req.role == Role::Owner {
        return Err(ApiError::bad_request(
            "bad-role",
            "Invite people as editors or viewers. You can make them owners once they've joined.",
        ));
    }
    let uses = req.uses.unwrap_or(1);
    let days = req.days.unwrap_or(DEFAULT_DAYS);
    if !(1..=MAX_USES).contains(&uses) || !(1..=MAX_DAYS).contains(&days) {
        return Err(ApiError::bad_request(
            "bad-invite",
            format!("Invites last 1 to {MAX_DAYS} days and can be used 1 to {MAX_USES} times."),
        ));
    }
    let role = req.role;
    let (id, code, expires_at) = state
        .db
        .call(move |c| {
            require(c, &workspace, &session.user.id, Role::Owner)?;
            Ok::<_, ApiError>(create(
                c,
                Some((&workspace, role)),
                Some(&session.user.id),
                uses,
                days,
            )?)
        })
        .await?;
    Ok((
        StatusCode::CREATED,
        Json(CreatedInvite {
            url: invite_url(&state, &code),
            id,
            code,
            role: Some(role),
            uses_left: uses,
            expires_at,
        }),
    ))
}

pub async fn list_invites(
    Extract(state): Extract<AppState>,
    session: Session,
    Path(workspace): Path<String>,
) -> Result<Json<Vec<InviteSummary>>, ApiError> {
    let invites = state
        .db
        .call(move |c| {
            require(c, &workspace, &session.user.id, Role::Owner)?;
            Ok::<_, ApiError>(active_for(c, &workspace)?)
        })
        .await?;
    Ok(Json(
        invites
            .into_iter()
            .map(|i| InviteSummary {
                id: i.id,
                role: i.role,
                uses_left: i.uses_left,
                expires_at: i.expires_at,
                created_at: i.created_at,
                created_by: i.invited_by,
            })
            .collect(),
    ))
}

pub async fn revoke_invite(
    Extract(state): Extract<AppState>,
    session: Session,
    Path((workspace, id)): Path<(String, String)>,
) -> Result<StatusCode, ApiError> {
    state
        .db
        .call(move |c| {
            require(c, &workspace, &session.user.id, Role::Owner)?;
            let removed = c.execute(
                "DELETE FROM invites WHERE id = ?1 AND workspace_id = ?2",
                [&id, &workspace],
            )?;
            if removed == 0 {
                return Err(invite_gone());
            }
            Ok(())
        })
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

enum Link {
    Invite(Invite),
    Pass(Pass),
}

fn find_link(conn: &Connection, code: &str) -> Result<Option<Link>, Error> {
    if let Some(pass) = people::find_pass(conn, code)? {
        return Ok(Some(Link::Pass(pass)));
    }
    Ok(find_valid(conn, code)?.map(Link::Invite))
}

async fn use_pass(
    state: &AppState,
    code: String,
    pass: Pass,
    req: AcceptInvite,
    lifetime: i64,
) -> Result<AcceptedInvite, ApiError> {
    let new_hash = match (pass.kind, req.password) {
        (LinkKind::Reset, Some(password)) => {
            accounts::check_password(&password)?;
            Some(state.hash_password(password).await?)
        }
        (LinkKind::Reset, None) => {
            return Err(ApiError::bad_request(
                "password-needed",
                "Choose a new password.",
            ));
        }
        _ => None,
    };
    let user = pass.user;
    let (signed_in, resets) = (user.clone(), new_hash.is_some());
    let token = state
        .db
        .call(move |c| {
            let tx = c.transaction()?;
            if !people::use_pass(&tx, &code)? {
                return Err(invite_gone());
            }
            if let Some(hash) = new_hash {
                tx.execute(
                    "UPDATE users SET password_hash = ?2 WHERE id = ?1",
                    [&user.id, &hash],
                )?;
                tx.execute("DELETE FROM sessions WHERE user_id = ?1", [&user.id])?;
                tx.execute("DELETE FROM passes WHERE user_id = ?1", [&user.id])?;
            }
            let token = create_session(&tx, &user.id, req.device.as_deref(), lifetime)?;
            tx.commit()?;
            Ok::<_, ApiError>(token)
        })
        .await?;
    if resets {
        state.clear_failures(&signed_in.username);
        state.hub.kick_user(&signed_in.id, None);
    }
    Ok(AcceptedInvite {
        session: Some(SessionResponse {
            token,
            user: signed_in,
        }),
        workspace: None,
    })
}

pub async fn invite_info(
    Extract(state): Extract<AppState>,
    Path(code): Path<String>,
) -> Result<Json<InviteInfo>, ApiError> {
    let found = state.db.call(move |c| find_link(c, &code)).await?;
    let invite = match found {
        Some(Link::Pass(pass)) => {
            return Ok(Json(InviteInfo {
                kind: pass.kind,
                user: Some(pass.user),
                workspace: None,
                role: None,
                invited_by: None,
                expires_at: pass.expires_at,
            }));
        }
        Some(Link::Invite(invite)) => invite,
        None => return Err(invite_gone()),
    };
    Ok(Json(InviteInfo {
        kind: LinkKind::Join,
        user: None,
        workspace: invite.workspace,
        role: invite.role,
        invited_by: invite.invited_by.map(|u| u.name),
        expires_at: invite.expires_at,
    }))
}

pub async fn accept_invite(
    Extract(state): Extract<AppState>,
    MaybeSession(session): MaybeSession,
    Path(code): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<impl IntoResponse, ApiError> {
    let mut accepted = accept(&state, session, code, body).await?;
    let cookie = accepted
        .session
        .as_mut()
        .and_then(|session| give_session(&state, &headers, session));
    Ok((cookie, Json(accepted)))
}

async fn accept(
    state: &AppState,
    session: Option<Session>,
    code: String,
    body: Bytes,
) -> Result<AcceptedInvite, ApiError> {
    let req: AcceptInvite = if body.iter().all(u8::is_ascii_whitespace) {
        AcceptInvite::default()
    } else {
        serde_json::from_slice(&body)
            .map_err(|e| ApiError::bad_request("bad-request", e.to_string()))?
    };
    let lifetime = state.config.session_ms();
    let lookup = code.clone();
    match state.db.call(move |c| find_link(c, &lookup)).await? {
        Some(Link::Pass(pass)) => {
            return use_pass(state, code, pass, req, lifetime).await;
        }
        Some(Link::Invite(_)) => {}
        None => return Err(invite_gone()),
    }
    let account = match (&session, req.account) {
        (Some(_), _) => None,
        (None, Some(account)) => Some(state.prepare_account(account).await?),
        (None, None) => {
            return Err(ApiError::bad_request(
                "account-needed",
                "Sign in, or choose a username and password, to accept this invite.",
            ));
        }
    };
    let accepted = state
        .db
        .call(move |c| {
            let tx = c.transaction()?;
            let invite = find_valid(&tx, &code)?.ok_or_else(invite_gone)?;
            let (user_id, new_session) = match (session, account) {
                (Some(session), _) => (session.user.id, None),
                (None, Some(account)) => {
                    let created = account.insert(&tx, lifetime)?;
                    (created.user.id.clone(), Some(created))
                }
                (None, None) => unreachable!("checked before the transaction"),
            };
            let workspace = match (invite.workspace, invite.role) {
                (Some(workspace), Some(role)) => {
                    let existing = role_of(&tx, &workspace.id, &user_id)?;
                    if existing.is_none() {
                        add_member(&tx, &workspace.id, &user_id, role)?;
                        use_once(&tx, &invite.id)?;
                    }
                    Some(WorkspaceSummary {
                        id: workspace.id,
                        name: workspace.name,
                        role: existing.unwrap_or(role),
                    })
                }
                _ => {
                    if new_session.is_none() {
                        return Err(ApiError::conflict(
                            "already-signed-up",
                            "This invite is for creating an account, and you already have one.",
                        ));
                    }
                    use_once(&tx, &invite.id)?;
                    None
                }
            };
            tx.commit()?;
            Ok::<_, ApiError>(AcceptedInvite {
                session: new_session,
                workspace,
            })
        })
        .await?;
    Ok(accepted)
}

pub async fn invite_page(
    Extract(state): Extract<AppState>,
    Path(code): Path<String>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    if state.config.web
        && let Some(page) = web::index(&headers)
    {
        return Ok(page);
    }
    let lookup = code.clone();
    let found = state.db.call(move |c| find_link(c, &lookup)).await?;
    let server = escape(&state.config.base_url());
    let heading = match &found {
        Some(Link::Pass(pass)) if pass.kind == LinkKind::Reset => {
            format!("Choose a new password for {}", escape(&pass.user.name))
        }
        Some(Link::Pass(pass)) => {
            format!("Sign in to Folio as {}", escape(&pass.user.name))
        }
        Some(Link::Invite(invite)) => {
            let by = match &invite.invited_by {
                Some(user) => format!("{} invited you", escape(&user.name)),
                None => "You're invited".to_owned(),
            };
            match (&invite.workspace, invite.role) {
                (Some(w), Some(role)) => format!(
                    "{by} to join <strong>{}</strong> as {} {}",
                    escape(&w.name),
                    if role == Role::Editor { "an" } else { "a" },
                    role.as_str()
                ),
                _ => format!("{by} to make an account"),
            }
        }
        None => String::new(),
    };
    let body = if found.is_some() {
        let link = invite_url(&state, &code);
        format!(
            "<h1>{heading}</h1>\
             <p><a class=\"open\" href=\"folio://open?link={}\">Open in Folio</a></p>\
             <p>If nothing opens, copy this link, then in Folio click the workspace name at the top \
             of the sidebar and choose <strong>Use a link</strong>.</p>\
             <p><code>{}</code></p>\
             <p class=\"muted\">Server: {server}</p>",
            percent_encode(&link),
            escape(&link)
        )
    } else {
        "<h1>This link has expired</h1>\
         <p>It was already used or it's too old. Ask whoever sent it for a new one.</p>"
            .to_owned()
    };
    Ok(Html(format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
         <meta name=\"referrer\" content=\"no-referrer\"><title>Folio</title>\
         <style>body{{font:16px/1.5 system-ui,sans-serif;max-width:32rem;margin:15vh auto;padding:0 16px;\
         color:#e9eceb;background:#161819}}h1{{font-size:1.4rem;font-weight:600}}.muted{{color:#9aa3a3}}\
         .open{{display:inline-block;padding:10px 18px;border-radius:8px;background:#8fcdea;color:#10181c;\
         font-weight:600;text-decoration:none}}code{{overflow-wrap:anywhere;font-size:.85rem}}\
         @media (prefers-color-scheme: light){{body{{color:#181c1d;background:#fdfefe}}.muted{{color:#5a6566}}\
         .open{{background:#146189;color:#fff}}}}</style>\
         </head><body>{body}</body></html>"
    ))
    .into_response())
}

fn percent_encode(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                char::from(b).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::accounts::insert_user;
    use crate::db::Db;

    #[test]
    fn invites_expire_and_run_out() {
        let db = Db::open_in_memory().unwrap();
        db.with(|c| {
            let ann = insert_user(c, "ann", "Ann", "h").unwrap();
            let ws = crate::workspaces::create(c, "Home", &ann.id)?;
            let (_, code, _) = create(c, Some((&ws, Role::Editor)), Some(&ann.id), 2, 7)?;
            let invite = find_valid(c, &code)?.unwrap();
            assert_eq!(invite.workspace.unwrap().name, "Home");
            assert_eq!(invite.role, Some(Role::Editor));
            assert_eq!(invite.invited_by.unwrap(), ann);

            use_once(c, &invite.id)?;
            assert_eq!(find_valid(c, &code)?.unwrap().uses_left, 1);
            use_once(c, &invite.id)?;
            assert!(find_valid(c, &code)?.is_none());

            let (_, old, _) = create(c, None, None, 1, 7)?;
            c.execute("UPDATE invites SET expires_at = 0", [])?;
            assert!(find_valid(c, &old)?.is_none());
            assert!(find_valid(c, "made-up")?.is_none());
            Ok::<_, rusqlite::Error>(())
        })
        .unwrap();
    }
}
