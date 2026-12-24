use axum::Json;
use axum::extract::{Path, State as Extract};
use axum::http::StatusCode;
use folio_core::{AttachmentStore, ids, time};
use folio_protocol::api::{Member, Role, SetRole, Workspace, WorkspaceName, WorkspaceSummary};
use rusqlite::{Connection, OptionalExtension, Transaction, params};

use crate::auth::{Session, role_from};
use crate::error::JsonBody;
use crate::{ApiError, AppState, Error, accounts};

const MAX_WORKSPACE_NAME_CHARS: usize = 80;

pub fn role_of(conn: &Connection, workspace: &str, user: &str) -> rusqlite::Result<Option<Role>> {
    conn.query_row(
        "SELECT role FROM members WHERE workspace_id = ?1 AND user_id = ?2",
        [workspace, user],
        |row| Ok(role_from(row.get_ref(0)?.as_str()?)),
    )
    .optional()
}

pub fn require(
    conn: &Connection,
    workspace: &str,
    user: &str,
    min: Role,
) -> Result<Role, ApiError> {
    let Some(role) = role_of(conn, workspace, user)? else {
        return Err(ApiError::not_found(
            "workspace-not-found",
            "There's no workspace with that id, or you aren't a member of it.",
        ));
    };
    if role < min {
        return Err(ApiError::forbidden(match min {
            Role::Owner => "Only the workspace's owners can do that.",
            _ => "Viewers can read this workspace but not change it.",
        }));
    }
    Ok(role)
}

pub fn check_name(raw: &str) -> Result<String, ApiError> {
    let name = raw.trim();
    if name.is_empty()
        || name.chars().count() > MAX_WORKSPACE_NAME_CHARS
        || name.chars().any(char::is_control)
    {
        return Err(ApiError::bad_request(
            "bad-name",
            format!("Workspace names are 1 to {MAX_WORKSPACE_NAME_CHARS} characters."),
        ));
    }
    Ok(name.to_owned())
}

pub fn create(conn: &mut Connection, name: &str, owner: &str) -> rusqlite::Result<String> {
    let id = ids::new_id();
    let now = time::now_ms();
    let tx = conn.transaction()?;
    tx.execute(
        "INSERT INTO workspaces (id, name, created_at) VALUES (?1, ?2, ?3)",
        params![id, name, now],
    )?;
    add_member(&tx, &id, owner, Role::Owner)?;
    tx.commit()?;
    Ok(id)
}

pub fn add_member(
    conn: &Connection,
    workspace: &str,
    user: &str,
    role: Role,
) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO members (workspace_id, user_id, role, joined_at) VALUES (?1, ?2, ?3, ?4)",
        params![workspace, user, role.as_str(), time::now_ms()],
    )?;
    Ok(())
}

pub fn find(conn: &Connection, id_or_name: &str) -> rusqlite::Result<Vec<(String, String)>> {
    let mut stmt = conn.prepare(
        "SELECT id, name FROM workspaces WHERE id = ?1 OR name = ?1 COLLATE NOCASE ORDER BY id",
    )?;
    stmt.query_map([id_or_name], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect()
}

pub fn attachment_bytes(conn: &Connection, workspace: &str) -> rusqlite::Result<u64> {
    conn.query_row(
        "SELECT COALESCE(SUM(size), 0) FROM attachments WHERE workspace_id = ?1",
        [workspace],
        |row| row.get::<_, i64>(0),
    )
    .map(|n| n.max(0) as u64)
}

fn owners(tx: &Transaction<'_>, workspace: &str) -> rusqlite::Result<i64> {
    tx.query_row(
        "SELECT COUNT(*) FROM members WHERE workspace_id = ?1 AND role = 'owner'",
        [workspace],
        |row| row.get(0),
    )
}

pub fn delete(tx: &Transaction<'_>, workspace: &str) -> rusqlite::Result<Vec<String>> {
    let orphans = tx
        .prepare(
            "SELECT hash FROM attachments a WHERE workspace_id = ?1 AND NOT EXISTS (
                 SELECT 1 FROM attachments b WHERE b.hash = a.hash AND b.workspace_id <> ?1)",
        )?
        .query_map([workspace], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    tx.execute("DELETE FROM workspaces WHERE id = ?1", [workspace])?;
    Ok(orphans)
}

pub fn remove_files(files: &AttachmentStore, orphans: &[String]) {
    for hash in orphans {
        if let Ok(path) = files.file(hash)
            && let Err(e) = std::fs::remove_file(&path)
            && e.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!("could not remove {}: {e}", path.display());
        }
    }
}

fn last_owner_error() -> ApiError {
    ApiError::conflict(
        "last-owner",
        "A workspace needs at least one owner. Make someone else an owner first.",
    )
}

pub async fn create_workspace(
    Extract(state): Extract<AppState>,
    session: Session,
    JsonBody(req): JsonBody<WorkspaceName>,
) -> Result<(StatusCode, Json<WorkspaceSummary>), ApiError> {
    let name = check_name(&req.name)?;
    let owner = session.user.id;
    let summary = state
        .db
        .call(move |c| {
            let id = create(c, &name, &owner)?;
            Ok::<_, Error>(WorkspaceSummary {
                id,
                name,
                role: Role::Owner,
            })
        })
        .await?;
    Ok((StatusCode::CREATED, Json(summary)))
}

pub async fn get_workspace(
    Extract(state): Extract<AppState>,
    session: Session,
    Path(id): Path<String>,
) -> Result<Json<Workspace>, ApiError> {
    let quota = state.config.attachment_quota();
    let workspace = state
        .db
        .call(move |c| {
            let role = require(c, &id, &session.user.id, Role::Viewer)?;
            let name: String =
                c.query_row("SELECT name FROM workspaces WHERE id = ?1", [&id], |r| {
                    r.get(0)
                })?;
            Ok::<_, ApiError>(Workspace {
                attachment_bytes: attachment_bytes(c, &id)?,
                attachment_quota: quota,
                id,
                name,
                role,
            })
        })
        .await?;
    Ok(Json(workspace))
}

pub async fn rename_workspace(
    Extract(state): Extract<AppState>,
    session: Session,
    Path(id): Path<String>,
    JsonBody(req): JsonBody<WorkspaceName>,
) -> Result<Json<WorkspaceSummary>, ApiError> {
    let name = check_name(&req.name)?;
    let summary = state
        .db
        .call(move |c| {
            let role = require(c, &id, &session.user.id, Role::Owner)?;
            c.execute(
                "UPDATE workspaces SET name = ?2 WHERE id = ?1",
                params![id, name],
            )?;
            Ok::<_, ApiError>(WorkspaceSummary { id, name, role })
        })
        .await?;
    Ok(Json(summary))
}

pub async fn delete_workspace(
    Extract(state): Extract<AppState>,
    session: Session,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let workspace = id.clone();
    let files = state.attachments.clone();
    state
        .db
        .call(move |c| {
            require(c, &workspace, &session.user.id, Role::Owner)?;
            let tx = c.transaction()?;
            let orphans = delete(&tx, &workspace)?;
            tx.commit()?;
            remove_files(&files, &orphans);
            Ok::<_, ApiError>(())
        })
        .await?;
    state.hub.close_workspace(&id);
    Ok(StatusCode::NO_CONTENT)
}

pub async fn list_members(
    Extract(state): Extract<AppState>,
    session: Session,
    Path(id): Path<String>,
) -> Result<Json<Vec<Member>>, ApiError> {
    let members = state
        .db
        .call(move |c| {
            require(c, &id, &session.user.id, Role::Viewer)?;
            let mut stmt = c.prepare(
                "SELECT u.id, u.username, u.name, m.role, m.joined_at
                 FROM members m JOIN users u ON u.id = m.user_id
                 WHERE m.workspace_id = ?1 ORDER BY m.joined_at, u.username",
            )?;
            let members = stmt
                .query_map([&id], |row| {
                    Ok(Member {
                        user: accounts::user_from(row)?,
                        role: role_from(row.get_ref(3)?.as_str()?),
                        joined_at: row.get(4)?,
                    })
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            Ok::<_, ApiError>(members)
        })
        .await?;
    Ok(Json(members))
}

pub async fn set_role(
    Extract(state): Extract<AppState>,
    session: Session,
    Path((id, user)): Path<(String, String)>,
    JsonBody(req): JsonBody<SetRole>,
) -> Result<StatusCode, ApiError> {
    state
        .db
        .call(move |c| {
            require(c, &id, &session.user.id, Role::Owner)?;
            let tx = c.transaction()?;
            let Some(current) = role_of(&tx, &id, &user)? else {
                return Err(member_not_found());
            };
            if current == Role::Owner && req.role != Role::Owner && owners(&tx, &id)? <= 1 {
                return Err(last_owner_error());
            }
            tx.execute(
                "UPDATE members SET role = ?3 WHERE workspace_id = ?1 AND user_id = ?2",
                params![id, user, req.role.as_str()],
            )?;
            tx.commit()?;
            Ok(())
        })
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn remove_member(
    Extract(state): Extract<AppState>,
    session: Session,
    Path((id, user)): Path<(String, String)>,
) -> Result<StatusCode, ApiError> {
    let (workspace, removed) = (id.clone(), user.clone());
    state
        .db
        .call(move |c| {
            let min = if user == session.user.id {
                Role::Viewer
            } else {
                Role::Owner
            };
            require(c, &id, &session.user.id, min)?;
            let tx = c.transaction()?;
            let Some(current) = role_of(&tx, &id, &user)? else {
                return Err(member_not_found());
            };
            if current == Role::Owner && owners(&tx, &id)? <= 1 {
                return Err(last_owner_error());
            }
            tx.execute(
                "DELETE FROM members WHERE workspace_id = ?1 AND user_id = ?2",
                params![id, user],
            )?;
            tx.commit()?;
            Ok(())
        })
        .await?;
    state.hub.revoke(&removed, &workspace);
    Ok(StatusCode::NO_CONTENT)
}

fn member_not_found() -> ApiError {
    ApiError::not_found(
        "member-not-found",
        "That person isn't a member of this workspace.",
    )
}
