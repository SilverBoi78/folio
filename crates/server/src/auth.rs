use std::time::{Duration, Instant};

use axum::Json;
use axum::extract::{FromRequestParts, State as Extract};
use axum::http::StatusCode;
use axum::http::header::AUTHORIZATION;
use axum::http::request::Parts;
use folio_core::time;
use folio_protocol::PROTOCOL_VERSION;
use folio_protocol::api::{
    LoginRequest, Me, Role, ServerInfo, SessionResponse, SignupRequest, User, WorkspaceSummary,
};
use rusqlite::{Connection, OptionalExtension, params};

use crate::error::JsonBody;
use crate::{ApiError, AppState, Error, accounts};

const REFRESH_AFTER_MS: i64 = 3_600_000;
const MAX_FAILURES: u32 = 10;
const FAILURE_WINDOW: Duration = Duration::from_secs(15 * 60);

pub fn random_hex(bytes: usize) -> String {
    let mut buf = vec![0u8; bytes];
    getrandom::fill(&mut buf).expect("the OS random number generator is available");
    buf.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn secret_hash(secret: &str) -> String {
    blake3::hash(secret.as_bytes()).to_hex().to_string()
}

#[derive(Debug, Clone)]
pub struct Session {
    pub id: String,
    pub user: User,
}

pub fn create_session(
    conn: &Connection,
    user_id: &str,
    device: Option<&str>,
    lifetime_ms: i64,
) -> rusqlite::Result<String> {
    let token = random_hex(32);
    let now = time::now_ms();
    let device = device
        .map(|d| d.trim().chars().take(80).collect::<String>())
        .filter(|d| !d.is_empty());
    conn.execute("DELETE FROM sessions WHERE expires_at <= ?1", [now])?;
    conn.execute(
        "INSERT INTO sessions (id, user_id, device, created_at, last_seen_at, expires_at)
         VALUES (?1, ?2, ?3, ?4, ?4, ?5)",
        params![secret_hash(&token), user_id, device, now, now + lifetime_ms],
    )?;
    Ok(token)
}

pub fn lookup_session(
    conn: &Connection,
    token: &str,
    lifetime_ms: i64,
) -> rusqlite::Result<Option<Session>> {
    let id = secret_hash(token);
    let now = time::now_ms();
    let found = conn
        .query_row(
            "SELECT u.id, u.username, u.name, s.expires_at, s.last_seen_at
             FROM sessions s JOIN users u ON u.id = s.user_id WHERE s.id = ?1",
            [&id],
            |row| {
                Ok((
                    accounts::user_from(row)?,
                    row.get::<_, i64>(3)?,
                    row.get::<_, i64>(4)?,
                ))
            },
        )
        .optional()?;
    let Some((user, expires_at, last_seen_at)) = found else {
        return Ok(None);
    };
    if expires_at <= now {
        conn.execute("DELETE FROM sessions WHERE id = ?1", [&id])?;
        return Ok(None);
    }
    if now - last_seen_at > REFRESH_AFTER_MS {
        conn.execute(
            "UPDATE sessions SET last_seen_at = ?2, expires_at = ?3 WHERE id = ?1",
            params![id, now, now + lifetime_ms],
        )?;
    }
    Ok(Some(Session { id, user }))
}

pub fn bearer(parts: &Parts) -> Option<&str> {
    let value = parts.headers.get(AUTHORIZATION)?.to_str().ok()?;
    let (scheme, token) = value.split_once(' ')?;
    let token = token.trim();
    (scheme.eq_ignore_ascii_case("bearer") && !token.is_empty()).then_some(token)
}

impl FromRequestParts<AppState> for Session {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        let token = bearer(parts).ok_or_else(ApiError::unauthorized)?.to_owned();
        let lifetime = state.config.session_ms();
        state
            .db
            .call(move |c| lookup_session(c, &token, lifetime).map_err(Error::from))
            .await?
            .ok_or_else(ApiError::unauthorized)
    }
}

pub struct MaybeSession(pub Option<Session>);

impl FromRequestParts<AppState> for MaybeSession {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        if bearer(parts).is_none() {
            return Ok(Self(None));
        }
        Session::from_request_parts(parts, state)
            .await
            .map(|s| Self(Some(s)))
    }
}

pub async fn server_info(Extract(state): Extract<AppState>) -> Json<ServerInfo> {
    Json(ServerInfo {
        name: "folio".into(),
        version: env!("CARGO_PKG_VERSION").into(),
        protocol: PROTOCOL_VERSION,
        open_signup: state.config.open_signup,
    })
}

pub async fn login(
    Extract(state): Extract<AppState>,
    JsonBody(req): JsonBody<LoginRequest>,
) -> Result<Json<SessionResponse>, ApiError> {
    let username = req.username.trim().to_lowercase();
    state.check_throttle(&username)?;
    let lookup = username.clone();
    let found = state
        .db
        .call(move |c| accounts::user_with_hash(c, &lookup).map_err(Error::from))
        .await?;
    let (user, hash) = match found {
        Some((user, hash)) => (Some(user), hash),
        None => (None, accounts::dummy_hash().to_owned()),
    };
    let matches = state.verify_password(hash, req.password).await?;
    let Some(user) = user.filter(|_| matches) else {
        state.record_failure(&username);
        return Err(ApiError::new(
            StatusCode::UNAUTHORIZED,
            "wrong-login",
            "That username and password don't match.",
        ));
    };
    state.clear_failures(&username);
    let lifetime = state.config.session_ms();
    let user_id = user.id.clone();
    let token = state
        .db
        .call(move |c| {
            create_session(c, &user_id, req.device.as_deref(), lifetime).map_err(Error::from)
        })
        .await?;
    Ok(Json(SessionResponse { token, user }))
}

pub async fn signup(
    Extract(state): Extract<AppState>,
    JsonBody(req): JsonBody<SignupRequest>,
) -> Result<(StatusCode, Json<SessionResponse>), ApiError> {
    if !state.config.open_signup {
        return Err(ApiError::forbidden(
            "This server is invite-only. Ask its owner for an invite link.",
        ));
    }
    let account = state.prepare_account(req).await?;
    let lifetime = state.config.session_ms();
    let session = state
        .db
        .call(move |c| {
            let tx = c.transaction()?;
            let session = account.insert(&tx, lifetime)?;
            tx.commit()?;
            Ok::<_, ApiError>(session)
        })
        .await?;
    Ok((StatusCode::CREATED, Json(session)))
}

pub async fn logout(
    Extract(state): Extract<AppState>,
    session: Session,
) -> Result<StatusCode, ApiError> {
    let id = session.id.clone();
    state
        .db
        .call(move |c| {
            c.execute("DELETE FROM sessions WHERE id = ?1", [&id])
                .map_err(Error::from)
        })
        .await?;
    state.hub.kick_session(&session.id);
    Ok(StatusCode::NO_CONTENT)
}

pub async fn me(Extract(state): Extract<AppState>, session: Session) -> Result<Json<Me>, ApiError> {
    let user_id = session.user.id.clone();
    let (admin, workspaces) = state
        .db
        .call(move |c| {
            Ok::<_, Error>((
                crate::people::is_admin(c, &user_id)?,
                workspaces_of(c, &user_id)?,
            ))
        })
        .await?;
    Ok(Json(Me {
        user: session.user,
        admin,
        workspaces,
    }))
}

pub fn workspaces_of(conn: &Connection, user_id: &str) -> rusqlite::Result<Vec<WorkspaceSummary>> {
    let mut stmt = conn.prepare(
        "SELECT w.id, w.name, m.role FROM members m JOIN workspaces w ON w.id = m.workspace_id
         WHERE m.user_id = ?1 ORDER BY w.name COLLATE NOCASE, w.id",
    )?;
    stmt.query_map([user_id], |row| {
        Ok(WorkspaceSummary {
            id: row.get(0)?,
            name: row.get(1)?,
            role: role_from(row.get_ref(2)?.as_str()?),
        })
    })?
    .collect()
}

pub(crate) fn role_from(s: &str) -> Role {
    Role::parse(s).unwrap_or(Role::Viewer)
}

pub struct NewAccount {
    username: String,
    name: String,
    hash: String,
    device: Option<String>,
}

impl NewAccount {
    pub fn insert(&self, conn: &Connection, lifetime_ms: i64) -> Result<SessionResponse, ApiError> {
        let user = accounts::insert_user(conn, &self.username, &self.name, &self.hash)?;
        let token = create_session(conn, &user.id, self.device.as_deref(), lifetime_ms)?;
        Ok(SessionResponse { token, user })
    }
}

impl crate::State {
    pub async fn prepare_account(&self, req: SignupRequest) -> Result<NewAccount, ApiError> {
        let username = accounts::normalize_username(&req.username)?;
        let name = accounts::normalize_name(req.name.as_deref(), &username)?;
        accounts::check_password(&req.password)?;
        let hash = self.hash_password(req.password).await?;
        Ok(NewAccount {
            username,
            name,
            hash,
            device: req.device,
        })
    }

    pub(crate) fn check_throttle(&self, username: &str) -> Result<(), ApiError> {
        let failures = self
            .login_failures
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        match failures.get(username) {
            Some((count, since)) if *count >= MAX_FAILURES && since.elapsed() < FAILURE_WINDOW => {
                Err(ApiError::new(
                    StatusCode::TOO_MANY_REQUESTS,
                    "too-many-attempts",
                    "Too many wrong passwords. Wait 15 minutes and try again.",
                ))
            }
            _ => Ok(()),
        }
    }

    pub(crate) fn record_failure(&self, username: &str) {
        let mut failures = self
            .login_failures
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        failures.retain(|_, (_, since)| since.elapsed() < FAILURE_WINDOW);
        let entry = failures
            .entry(username.to_owned())
            .or_insert((0, Instant::now()));
        entry.0 += 1;
    }

    pub(crate) fn clear_failures(&self, username: &str) {
        let mut failures = self
            .login_failures
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        failures.remove(username);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;

    #[test]
    fn tokens_are_random_and_stored_hashed() {
        let db = Db::open_in_memory().unwrap();
        db.with(|c| {
            let ann = accounts::insert_user(c, "ann", "Ann", "h").unwrap();
            let a = create_session(c, &ann.id, Some("Laptop"), 60_000)?;
            let b = create_session(c, &ann.id, None, 60_000)?;
            assert_ne!(a, b);
            assert_eq!(a.len(), 64);
            let stored: Vec<String> = c
                .prepare("SELECT id FROM sessions")?
                .query_map([], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            assert!(!stored.contains(&a), "the raw token is never stored");

            let session = lookup_session(c, &a, 60_000)?.unwrap();
            assert_eq!(session.user, ann);
            assert_eq!(session.id, secret_hash(&a));
            assert!(lookup_session(c, "nope", 60_000)?.is_none());
            Ok::<_, rusqlite::Error>(())
        })
        .unwrap();
    }

    #[test]
    fn expired_sessions_are_removed_and_used_ones_extended() {
        let db = Db::open_in_memory().unwrap();
        db.with(|c| {
            let ann = accounts::insert_user(c, "ann", "Ann", "h").unwrap();
            let old = create_session(c, &ann.id, None, -1)?;
            assert!(lookup_session(c, &old, 60_000)?.is_none());
            let left: i64 = c.query_row("SELECT COUNT(*) FROM sessions", [], |r| r.get(0))?;
            assert_eq!(left, 0);

            let token = create_session(c, &ann.id, None, 60_000)?;
            c.execute("UPDATE sessions SET last_seen_at = 0", [])?;
            lookup_session(c, &token, 7 * 86_400_000)?.unwrap();
            let expires: i64 = c.query_row("SELECT expires_at FROM sessions", [], |r| r.get(0))?;
            assert!(expires > time::now_ms() + 6 * 86_400_000);
            Ok::<_, rusqlite::Error>(())
        })
        .unwrap();
    }
}
