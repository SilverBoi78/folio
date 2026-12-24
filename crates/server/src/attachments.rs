use axum::Json;
use axum::body::Bytes;
use axum::extract::{Path, State as Extract};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use folio_core::attachments::MAX_ATTACHMENT_BYTES;
use folio_core::time;
use folio_protocol::api::{Role, StoredAttachment};
use rusqlite::{Connection, OptionalExtension, params};

use crate::auth::Session;
use crate::workspaces::{attachment_bytes, require};
use crate::{ApiError, AppState, Error};

pub const BODY_LIMIT: usize = MAX_ATTACHMENT_BYTES + 1024;

fn check_hash(hash: &str) -> Result<(), ApiError> {
    let ok = hash.len() == 64
        && hash
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    if ok {
        Ok(())
    } else {
        Err(ApiError::bad_request(
            "bad-hash",
            "Attachments are addressed by the lowercase hex BLAKE3 hash of their bytes.",
        ))
    }
}

fn stored_size(conn: &Connection, workspace: &str, hash: &str) -> rusqlite::Result<Option<u64>> {
    conn.query_row(
        "SELECT size FROM attachments WHERE workspace_id = ?1 AND hash = ?2",
        [workspace, hash],
        |row| row.get::<_, i64>(0),
    )
    .optional()
    .map(|size| size.map(|n| n.max(0) as u64))
}

fn quota_error(quota: u64) -> ApiError {
    ApiError::new(
        StatusCode::PAYLOAD_TOO_LARGE,
        "quota-exceeded",
        format!(
            "This workspace has used its {} MB of attachment space. Ask the server's owner for more.",
            quota / (1024 * 1024)
        ),
    )
}

pub async fn put_attachment(
    Extract(state): Extract<AppState>,
    session: Session,
    Path((workspace, hash)): Path<(String, String)>,
    body: Bytes,
) -> Result<(StatusCode, Json<StoredAttachment>), ApiError> {
    check_hash(&hash)?;
    if body.len() > MAX_ATTACHMENT_BYTES {
        return Err(ApiError::new(
            StatusCode::PAYLOAD_TOO_LARGE,
            "too-large",
            format!(
                "Attachments can be at most {} MB.",
                MAX_ATTACHMENT_BYTES / (1024 * 1024)
            ),
        ));
    }
    if blake3::hash(&body).to_hex().as_str() != hash {
        return Err(ApiError::bad_request(
            "hash-mismatch",
            "The uploaded bytes don't match the hash in the address.",
        ));
    }
    let mime = folio_core::attachments::sniff_image(&body).ok_or_else(|| {
        ApiError::new(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "unsupported-type",
            "Only PNG, JPEG, GIF, WebP and AVIF images can be attached.",
        )
    })?;
    let size = body.len() as u64;
    let quota = state.config.attachment_quota();
    let stored = |id: &str| StoredAttachment {
        id: id.to_owned(),
        size,
        mime: mime.to_owned(),
    };

    let (ws, h, user) = (workspace.clone(), hash.clone(), session.user.id.clone());
    let exists = state
        .db
        .call(move |c| {
            require(c, &ws, &user, Role::Editor)?;
            if stored_size(c, &ws, &h)?.is_some() {
                return Ok(true);
            }
            if attachment_bytes(c, &ws)? + size > quota {
                return Err(quota_error(quota));
            }
            Ok::<_, ApiError>(false)
        })
        .await?;
    if exists {
        return Ok((StatusCode::OK, Json(stored(&hash))));
    }

    let files = state.attachments.clone();
    let (ws, h) = (workspace, hash.clone());
    state
        .db
        .call(move |c| {
            let tx = c.transaction()?;
            if stored_size(&tx, &ws, &h)?.is_none() {
                if attachment_bytes(&tx, &ws)? + size > quota {
                    return Err(quota_error(quota));
                }
                files.put(&body).map_err(Error::from)?;
                tx.execute(
                    "INSERT INTO attachments (workspace_id, hash, size, created_at) VALUES (?1, ?2, ?3, ?4)",
                    params![ws, h, size as i64, time::now_ms()],
                )?;
            }
            tx.commit()?;
            Ok::<_, ApiError>(())
        })
        .await?;
    Ok((StatusCode::CREATED, Json(stored(&hash))))
}

pub async fn get_attachment(
    Extract(state): Extract<AppState>,
    session: Session,
    Path((workspace, hash)): Path<(String, String)>,
) -> Result<Response, ApiError> {
    let in_browser = session.in_browser;
    check_hash(&hash)?;
    let (ws, h) = (workspace, hash.clone());
    let known = state
        .db
        .call(move |c| {
            require(c, &ws, &session.user.id, Role::Viewer)?;
            Ok::<_, ApiError>(stored_size(c, &ws, &h)?.is_some())
        })
        .await?;
    let missing = || {
        ApiError::not_found(
            "attachment-not-found",
            "That attachment isn't on the server.",
        )
    };
    if !known {
        return Err(missing());
    }
    let files = state.attachments.clone();
    let id = hash.clone();
    let (bytes, mime) = tokio::task::spawn_blocking(move || files.get(&id))
        .await
        .map_err(|e| Error::Task(e.to_string()))?
        .map_err(Error::from)?
        .ok_or_else(missing)?;
    let mut response = bytes.into_response();
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(mime));
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static(if in_browser {
            "no-store"
        } else {
            "private, max-age=31536000, immutable"
        }),
    );
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    if let Ok(etag) = HeaderValue::from_str(&format!("\"{hash}\"")) {
        headers.insert(header::ETAG, etag);
    }
    Ok(response)
}
