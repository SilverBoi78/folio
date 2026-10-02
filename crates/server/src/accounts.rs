use std::sync::OnceLock;

use argon2::Argon2;
use argon2::password_hash::phc::PasswordHash;
use argon2::password_hash::{PasswordHasher, PasswordVerifier};
use folio_core::{ids, time};
use folio_protocol::api::User;
use rusqlite::{Connection, OptionalExtension, params};

use crate::{ApiError, Error, Result};

pub const MIN_PASSWORD_CHARS: usize = 8;
const MAX_PASSWORD_BYTES: usize = 1024;
const MAX_NAME_CHARS: usize = 64;

pub fn normalize_username(raw: &str) -> Result<String, ApiError> {
    let username = raw.trim().to_lowercase();
    let ok = (2..=32).contains(&username.len())
        && username
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._-".contains(&b))
        && username.as_bytes()[0].is_ascii_alphanumeric();
    if ok {
        Ok(username)
    } else {
        Err(ApiError::bad_request(
            "bad-username",
            "Usernames are 2 to 32 letters, digits, dots, dashes or underscores, starting with a letter or digit.",
        ))
    }
}

pub fn normalize_name(raw: Option<&str>, username: &str) -> Result<String, ApiError> {
    let name = raw
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .unwrap_or(username);
    if name.chars().count() > MAX_NAME_CHARS || name.chars().any(char::is_control) {
        return Err(ApiError::bad_request(
            "bad-name",
            format!("Names are at most {MAX_NAME_CHARS} characters."),
        ));
    }
    Ok(name.to_owned())
}

pub fn check_password(password: &str) -> Result<(), ApiError> {
    if password.chars().count() < MIN_PASSWORD_CHARS {
        return Err(ApiError::bad_request(
            "weak-password",
            format!("Passwords need at least {MIN_PASSWORD_CHARS} characters."),
        ));
    }
    if password.len() > MAX_PASSWORD_BYTES {
        return Err(ApiError::bad_request(
            "bad-password",
            "That password is too long.",
        ));
    }
    Ok(())
}

pub fn hash_password(password: &str) -> Result<String> {
    Argon2::default()
        .hash_password(password.as_bytes())
        .map(|hash| hash.to_string())
        .map_err(|e| Error::Password(e.to_string()))
}

pub fn verify_password(hash: &str, password: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(hash) else {
        return false;
    };
    Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .is_ok()
}

pub fn dummy_hash() -> &'static str {
    static HASH: OnceLock<String> = OnceLock::new();
    HASH.get_or_init(|| hash_password(&ids::new_id()).unwrap_or_default())
}

pub fn insert_user(
    conn: &Connection,
    username: &str,
    name: &str,
    password_hash: &str,
) -> Result<User, ApiError> {
    let user = User {
        id: ids::new_id(),
        username: username.to_owned(),
        name: name.to_owned(),
    };
    let inserted = conn.execute(
        "INSERT INTO users (id, username, name, password_hash, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5) ON CONFLICT (username) DO NOTHING",
        params![
            user.id,
            user.username,
            user.name,
            password_hash,
            time::now_ms()
        ],
    )?;
    if inserted == 0 {
        return Err(ApiError::conflict(
            "username-taken",
            format!("The username {username} is already taken."),
        ));
    }
    Ok(user)
}

pub fn user_with_hash(
    conn: &Connection,
    username: &str,
) -> rusqlite::Result<Option<(User, String)>> {
    conn.query_row(
        "SELECT id, username, name, password_hash FROM users WHERE username = ?1",
        [username],
        |row| Ok((user_from(row)?, row.get(3)?)),
    )
    .optional()
}

pub fn get_user(conn: &Connection, id: &str) -> rusqlite::Result<Option<User>> {
    conn.query_row(
        "SELECT id, username, name FROM users WHERE id = ?1",
        [id],
        user_from,
    )
    .optional()
}

pub fn list_users(conn: &Connection) -> rusqlite::Result<Vec<(User, i64)>> {
    let mut stmt =
        conn.prepare("SELECT id, username, name, created_at FROM users ORDER BY username")?;
    stmt.query_map([], |row| Ok((user_from(row)?, row.get(3)?)))?
        .collect()
}

pub fn set_password(conn: &mut Connection, username: &str, password_hash: &str) -> Result<bool> {
    let tx = conn.transaction()?;
    let id: Option<String> = tx
        .query_row(
            "UPDATE users SET password_hash = ?2 WHERE username = ?1 RETURNING id",
            params![username, password_hash],
            |row| row.get(0),
        )
        .optional()?;
    if let Some(id) = &id {
        tx.execute("DELETE FROM sessions WHERE user_id = ?1", [id])?;
    }
    tx.commit()?;
    Ok(id.is_some())
}

pub(crate) fn user_from(row: &rusqlite::Row<'_>) -> rusqlite::Result<User> {
    Ok(User {
        id: row.get(0)?,
        username: row.get(1)?,
        name: row.get(2)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;

    #[test]
    fn usernames_are_normalized_and_checked() {
        assert_eq!(normalize_username("  Ann.Lee ").unwrap(), "ann.lee");
        for bad in ["a", "-ann", "ann lee", "ánn", &"a".repeat(33), ""] {
            assert!(normalize_username(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn names_default_to_the_username() {
        assert_eq!(normalize_name(None, "ann").unwrap(), "ann");
        assert_eq!(normalize_name(Some("  "), "ann").unwrap(), "ann");
        assert_eq!(normalize_name(Some(" Ann Lee "), "ann").unwrap(), "Ann Lee");
        assert!(normalize_name(Some("a\nb"), "ann").is_err());
    }

    #[test]
    fn passwords_hash_and_verify() {
        assert!(check_password("short").is_err());
        check_password("long enough").unwrap();
        let hash = hash_password("long enough").unwrap();
        assert!(hash.starts_with("$argon2id$"));
        assert!(verify_password(&hash, "long enough"));
        assert!(!verify_password(&hash, "long enougH"));
        assert!(!verify_password("not a hash", "long enough"));
        assert!(!verify_password(dummy_hash(), ""));
    }

    #[test]
    fn usernames_are_unique_and_new_passwords_end_sessions() {
        let db = Db::open_in_memory().unwrap();
        db.with(|c| {
            let ann = insert_user(c, "ann", "Ann", "h1").unwrap();
            let err = insert_user(c, "ann", "Other Ann", "h2").unwrap_err();
            assert_eq!(err.code, "username-taken");
            assert_eq!(
                user_with_hash(c, "ann")?.unwrap(),
                (ann.clone(), "h1".into())
            );
            assert_eq!(get_user(c, &ann.id)?.unwrap(), ann);

            c.execute(
                "INSERT INTO sessions VALUES ('s', ?1, NULL, 0, 0, 9999999999999)",
                [&ann.id],
            )?;
            assert!(set_password(c, "ann", "h3").unwrap());
            assert!(!set_password(c, "nobody", "h3").unwrap());
            let sessions: i64 = c.query_row("SELECT COUNT(*) FROM sessions", [], |r| r.get(0))?;
            assert_eq!(sessions, 0);
            assert_eq!(user_with_hash(c, "ann")?.unwrap().1, "h3");
            Ok::<_, rusqlite::Error>(())
        })
        .unwrap();
    }
}
