use axum::Json;
use axum::extract::{Path, State as Extract};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use folio_core::time;
use folio_protocol::api::{
    ChangePassword, ConfirmPassword, CreatedInvite, CreatedLink, Device, LinkKind, Person,
    SetAdmin, User,
};
use rusqlite::{Connection, OptionalExtension, params};

use crate::auth::{Session, forget_cookie, random_hex, secret_hash};
use crate::error::JsonBody;
use crate::{ApiError, AppState, Error, accounts, invites, workspaces};

const DEVICE_LINK_MS: i64 = 10 * 60_000;
const RESET_LINK_MS: i64 = 24 * 3_600_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pass {
    pub kind: LinkKind,
    pub user: User,
    pub expires_at: i64,
}

pub fn is_admin(conn: &Connection, user: &str) -> rusqlite::Result<bool> {
    conn.query_row("SELECT is_admin FROM users WHERE id = ?1", [user], |r| {
        r.get(0)
    })
    .optional()
    .map(|admin| admin.unwrap_or(false))
}

fn require_admin(conn: &Connection, user: &str) -> Result<(), ApiError> {
    if is_admin(conn, user)? {
        Ok(())
    } else {
        Err(ApiError::forbidden(
            "Only the people who run this server can do that.",
        ))
    }
}

pub fn set_admin(conn: &Connection, username: &str, admin: bool) -> rusqlite::Result<bool> {
    conn.execute(
        "UPDATE users SET is_admin = ?2 WHERE username = ?1",
        params![username, admin],
    )
    .map(|changed| changed > 0)
}

pub fn make_first_admin(conn: &Connection, user: &str) -> rusqlite::Result<bool> {
    conn.execute(
        "UPDATE users SET is_admin = 1
         WHERE id = ?1 AND NOT EXISTS (SELECT 1 FROM users WHERE is_admin = 1)",
        [user],
    )
    .map(|changed| changed > 0)
}

fn create_pass(
    conn: &Connection,
    user: &str,
    kind: LinkKind,
    lifetime_ms: i64,
) -> rusqlite::Result<(String, i64)> {
    let code = random_hex(16);
    let now = time::now_ms();
    let kind = if kind == LinkKind::Reset {
        "reset"
    } else {
        "device"
    };
    conn.execute(
        "DELETE FROM passes WHERE expires_at <= ?1 OR (user_id = ?2 AND kind = ?3)",
        params![now, user, kind],
    )?;
    conn.execute(
        "INSERT INTO passes (code_hash, user_id, kind, created_at, expires_at)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![secret_hash(&code), user, kind, now, now + lifetime_ms],
    )?;
    Ok((code, now + lifetime_ms))
}

pub fn find_pass(conn: &Connection, code: &str) -> rusqlite::Result<Option<Pass>> {
    conn.query_row(
        "SELECT u.id, u.username, u.name, p.kind, p.expires_at
         FROM passes p JOIN users u ON u.id = p.user_id
         WHERE p.code_hash = ?1 AND p.expires_at > ?2",
        params![secret_hash(code), time::now_ms()],
        |row| {
            Ok(Pass {
                user: accounts::user_from(row)?,
                kind: match row.get_ref(3)?.as_str()? {
                    "reset" => LinkKind::Reset,
                    _ => LinkKind::Device,
                },
                expires_at: row.get(4)?,
            })
        },
    )
    .optional()
}

pub fn use_pass(conn: &Connection, code: &str) -> rusqlite::Result<bool> {
    conn.execute(
        "DELETE FROM passes WHERE code_hash = ?1",
        [secret_hash(code)],
    )
    .map(|used| used > 0)
}

struct Removed {
    workspaces: Vec<String>,
    files: Vec<String>,
}

fn remove_account(conn: &mut Connection, user: &str) -> Result<Removed, ApiError> {
    let tx = conn.transaction()?;
    let needed: Vec<String> = tx
        .prepare(
            "SELECT w.name FROM members m JOIN workspaces w ON w.id = m.workspace_id
             WHERE m.user_id = ?1 AND m.role = 'owner'
               AND EXISTS (SELECT 1 FROM members o WHERE o.workspace_id = w.id AND o.user_id <> ?1)
               AND NOT EXISTS (SELECT 1 FROM members o
                   WHERE o.workspace_id = w.id AND o.user_id <> ?1 AND o.role = 'owner')
             ORDER BY w.name COLLATE NOCASE",
        )?
        .query_map([user], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    if !needed.is_empty() {
        return Err(ApiError::conflict(
            "last-owner",
            format!(
                "Other people still use {}, and it would be left without an owner. Make someone else an owner first.",
                needed.join(", ")
            ),
        ));
    }
    let stranded: bool = tx.query_row(
        "SELECT (SELECT is_admin FROM users WHERE id = ?1)
            AND EXISTS (SELECT 1 FROM users WHERE id <> ?1)
            AND NOT EXISTS (SELECT 1 FROM users WHERE id <> ?1 AND is_admin = 1)",
        [user],
        |r| r.get::<_, Option<bool>>(0).map(|v| v.unwrap_or(false)),
    )?;
    if stranded {
        return Err(last_admin_error());
    }
    let alone: Vec<String> = tx
        .prepare(
            "SELECT workspace_id FROM members m WHERE user_id = ?1
               AND NOT EXISTS (SELECT 1 FROM members o
                   WHERE o.workspace_id = m.workspace_id AND o.user_id <> ?1)",
        )?
        .query_map([user], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let mut files = Vec::new();
    for workspace in &alone {
        files.extend(workspaces::delete(&tx, workspace)?);
    }
    if tx.execute("DELETE FROM users WHERE id = ?1", [user])? == 0 {
        return Err(person_not_found());
    }
    tx.commit()?;
    Ok(Removed {
        workspaces: alone,
        files,
    })
}

fn finish_removal(state: &AppState, user: &str, removed: Removed) {
    workspaces::remove_files(&state.attachments, &removed.files);
    for workspace in &removed.workspaces {
        state.hub.close_workspace(workspace);
    }
    state.hub.kick_user(user, None);
}

fn last_admin_error() -> ApiError {
    ApiError::conflict(
        "last-admin",
        "Someone has to be able to run this server. Let another person manage it first.",
    )
}

fn person_not_found() -> ApiError {
    ApiError::not_found(
        "person-not-found",
        "That person doesn't have an account on this server anymore.",
    )
}

impl crate::State {
    async fn confirm_password(&self, session: &Session, password: String) -> Result<(), ApiError> {
        let username = session.user.username.clone();
        self.check_throttle(&username)?;
        let lookup = username.clone();
        let hash = self
            .db
            .call(move |c| accounts::user_with_hash(c, &lookup).map_err(Error::from))
            .await?
            .map(|(_, hash)| hash)
            .ok_or_else(ApiError::unauthorized)?;
        if self.verify_password(hash, password).await? {
            self.clear_failures(&username);
            Ok(())
        } else {
            self.record_failure(&username);
            Err(ApiError::new(
                StatusCode::FORBIDDEN,
                "wrong-password",
                "That isn't your current password.",
            ))
        }
    }
}

pub async fn list_devices(
    Extract(state): Extract<AppState>,
    session: Session,
) -> Result<Json<Vec<Device>>, ApiError> {
    let devices = state
        .db
        .call(move |c| {
            c.prepare(
                "SELECT id, device, created_at, last_seen_at FROM sessions
                 WHERE user_id = ?1 AND expires_at > ?2 ORDER BY last_seen_at DESC, created_at DESC",
            )?
            .query_map(params![session.user.id, time::now_ms()], |row| {
                let id: String = row.get(0)?;
                Ok(Device {
                    current: id == session.id,
                    id,
                    name: row.get(1)?,
                    created_at: row.get(2)?,
                    last_seen_at: row.get(3)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(ApiError::from)
        })
        .await?;
    Ok(Json(devices))
}

pub async fn sign_out_device(
    Extract(state): Extract<AppState>,
    session: Session,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let target = id.clone();
    state
        .db
        .call(move |c| {
            c.execute(
                "DELETE FROM sessions WHERE id = ?1 AND user_id = ?2",
                [&target, &session.user.id],
            )
            .map_err(Error::from)
        })
        .await?;
    state.hub.kick_session(&id);
    Ok(StatusCode::NO_CONTENT)
}

pub async fn create_device_link(
    Extract(state): Extract<AppState>,
    session: Session,
) -> Result<(StatusCode, Json<CreatedLink>), ApiError> {
    let (code, expires_at) = state
        .db
        .call(move |c| {
            create_pass(c, &session.user.id, LinkKind::Device, DEVICE_LINK_MS).map_err(Error::from)
        })
        .await?;
    Ok((
        StatusCode::CREATED,
        Json(CreatedLink {
            url: invites::invite_url(&state, &code),
            expires_at,
        }),
    ))
}

pub async fn change_password(
    Extract(state): Extract<AppState>,
    session: Session,
    JsonBody(req): JsonBody<ChangePassword>,
) -> Result<StatusCode, ApiError> {
    accounts::check_password(&req.password)?;
    state.confirm_password(&session, req.current).await?;
    let hash = state.hash_password(req.password).await?;
    let (user, keep) = (session.user.id.clone(), session.id.clone());
    state
        .db
        .call(move |c| {
            let tx = c.transaction()?;
            tx.execute(
                "UPDATE users SET password_hash = ?2 WHERE id = ?1",
                [&user, &hash],
            )?;
            tx.execute(
                "DELETE FROM sessions WHERE user_id = ?1 AND id <> ?2",
                [&user, &keep],
            )?;
            tx.execute("DELETE FROM passes WHERE user_id = ?1", [&user])?;
            tx.commit()?;
            Ok::<_, Error>(())
        })
        .await?;
    state.hub.kick_user(&session.user.id, Some(&session.id));
    Ok(StatusCode::NO_CONTENT)
}

pub async fn delete_me(
    Extract(state): Extract<AppState>,
    session: Session,
    JsonBody(req): JsonBody<ConfirmPassword>,
) -> Result<impl IntoResponse, ApiError> {
    state.confirm_password(&session, req.password).await?;
    let user = session.user.id.clone();
    let removed = state.db.call(move |c| remove_account(c, &user)).await?;
    finish_removal(&state, &session.user.id, removed);
    Ok((StatusCode::NO_CONTENT, forget_cookie(&state)))
}

pub async fn list_people(
    Extract(state): Extract<AppState>,
    session: Session,
) -> Result<Json<Vec<Person>>, ApiError> {
    let people = state
        .db
        .call(move |c| {
            require_admin(c, &session.user.id)?;
            c.prepare(
                "SELECT u.id, u.username, u.name, u.is_admin, u.created_at,
                    (SELECT MAX(last_seen_at) FROM sessions s WHERE s.user_id = u.id)
                 FROM users u ORDER BY u.name COLLATE NOCASE, u.username",
            )?
            .query_map([], |row| {
                Ok(Person {
                    user: accounts::user_from(row)?,
                    admin: row.get(3)?,
                    created_at: row.get(4)?,
                    last_seen_at: row.get(5)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(ApiError::from)
        })
        .await?;
    Ok(Json(people))
}

pub async fn invite_person(
    Extract(state): Extract<AppState>,
    session: Session,
) -> Result<(StatusCode, Json<CreatedInvite>), ApiError> {
    let (id, code, expires_at) = state
        .db
        .call(move |c| {
            require_admin(c, &session.user.id)?;
            Ok::<_, ApiError>(invites::create(
                c,
                None,
                Some(&session.user.id),
                1,
                invites::DEFAULT_DAYS,
            )?)
        })
        .await?;
    Ok((
        StatusCode::CREATED,
        Json(CreatedInvite {
            url: invites::invite_url(&state, &code),
            id,
            code,
            role: None,
            uses_left: 1,
            expires_at,
        }),
    ))
}

pub async fn create_reset_link(
    Extract(state): Extract<AppState>,
    session: Session,
    Path(person): Path<String>,
) -> Result<(StatusCode, Json<CreatedLink>), ApiError> {
    let (code, expires_at) = state
        .db
        .call(move |c| {
            require_admin(c, &session.user.id)?;
            if accounts::get_user(c, &person)?.is_none() {
                return Err(person_not_found());
            }
            Ok(create_pass(c, &person, LinkKind::Reset, RESET_LINK_MS)?)
        })
        .await?;
    Ok((
        StatusCode::CREATED,
        Json(CreatedLink {
            url: invites::invite_url(&state, &code),
            expires_at,
        }),
    ))
}

pub async fn change_person(
    Extract(state): Extract<AppState>,
    session: Session,
    Path(person): Path<String>,
    JsonBody(req): JsonBody<SetAdmin>,
) -> Result<StatusCode, ApiError> {
    state
        .db
        .call(move |c| {
            require_admin(c, &session.user.id)?;
            let tx = c.transaction()?;
            let changed = tx.execute(
                "UPDATE users SET is_admin = ?2 WHERE id = ?1",
                params![person, req.admin],
            )?;
            if changed == 0 {
                return Err(person_not_found());
            }
            let left: i64 =
                tx.query_row("SELECT COUNT(*) FROM users WHERE is_admin = 1", [], |r| {
                    r.get(0)
                })?;
            if left == 0 {
                return Err(last_admin_error());
            }
            tx.commit()?;
            Ok(())
        })
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn remove_person(
    Extract(state): Extract<AppState>,
    session: Session,
    Path(person): Path<String>,
) -> Result<StatusCode, ApiError> {
    if person == session.user.id {
        return Err(ApiError::bad_request(
            "own-account",
            "To remove yourself, delete your account instead.",
        ));
    }
    let target = person.clone();
    let removed = state
        .db
        .call(move |c| {
            require_admin(c, &session.user.id)?;
            remove_account(c, &target)
        })
        .await?;
    finish_removal(&state, &person, removed);
    Ok(StatusCode::NO_CONTENT)
}
