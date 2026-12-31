use chrono::Utc;
use rusqlite::Connection;

pub fn write_change_log(
    conn: &Connection,
    entity: &str,
    entity_id: &str,
    action: &str,
) -> Result<(), rusqlite::Error> {
    let now = Utc::now().timestamp_millis();
    conn.execute(
        "INSERT INTO sync_changelog (entity_type, entity_id, action, timestamp) VALUES (?1, ?2, ?3, ?4)",
        (entity, entity_id, action, now),
    )?;
    Ok(())
}

pub fn create_changelog_triggers(conn: &Connection) -> Result<(), rusqlite::Error> {
    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS sync_changelog (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            entity_type TEXT NOT NULL,
            entity_id TEXT NOT NULL,
            action TEXT NOT NULL,
            timestamp INTEGER NOT NULL,
            synced INTEGER DEFAULT 0
        );
    ",
    )?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub fn insert_note(
    conn: &rusqlite::Connection,
    id: &str,
    title: &str,
    content: &str,
    tags_json: &str,
    rev: i64,
    created_at: &str,
    updated_at: &str,
    device_id: &str,
    owner_profile_id: &str,
    visibility: &str,
) -> Result<(), rusqlite::Error> {
    conn.execute(
        "INSERT INTO notes (id, title, content, tags, rev, created_at, updated_at, origin_device_id, owner_profile_id, visibility)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        rusqlite::params![id, title, content, tags_json, rev, created_at, updated_at, device_id, owner_profile_id, visibility],
    )?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub fn update_note(
    conn: &rusqlite::Connection,
    title: &str,
    content: &str,
    tags_json: &str,
    rev: i64,
    updated_at: &str,
    visibility: &str,
    id: &str,
) -> Result<(), rusqlite::Error> {
    conn.execute(
        "UPDATE notes SET title = ?1, content = ?2, tags = ?3, rev = ?4, updated_at = ?5, visibility = ?6 WHERE id = ?7",
        rusqlite::params![title, content, tags_json, rev, updated_at, visibility, id],
    )?;
    Ok(())
}

pub fn soft_delete_note(
    conn: &rusqlite::Connection,
    now: &str,
    new_rev: i64,
    id: &str,
) -> Result<(), rusqlite::Error> {
    conn.execute(
        "UPDATE notes SET deleted_at = ?1, rev = ?2, updated_at = ?3 WHERE id = ?4",
        rusqlite::params![now, new_rev, now, id],
    )?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub fn update_profile(
    conn: &rusqlite::Connection,
    name: &str,
    role: &str,
    avatar: &Option<String>,
    pin_hash: &Option<String>,
    rev: i64,
    updated_at: &str,
    id: &str,
) -> Result<(), rusqlite::Error> {
    conn.execute(
        "UPDATE profiles SET name = ?1, role = ?2, avatar = ?3, pin_hash = ?4, rev = ?5, updated_at = ?6 WHERE id = ?7",
        rusqlite::params![name, role, avatar, pin_hash, rev, updated_at, id],
    )?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub fn insert_profile(
    conn: &rusqlite::Connection,
    id: &str,
    name: &str,
    role: &str,
    avatar: &Option<String>,
    pin_hash: &Option<String>,
    rev: i64,
    created_at: &str,
    updated_at: &str,
    device_id: &str,
    owner_profile_id: &str,
) -> Result<(), rusqlite::Error> {
    conn.execute(
        "INSERT INTO profiles (id, name, role, avatar, pin_hash, rev, created_at, updated_at, origin_device_id, owner_profile_id, visibility)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 'shared')",
        rusqlite::params![id, name, role, avatar, pin_hash, rev, created_at, updated_at, device_id, owner_profile_id],
    )?;
    Ok(())
}

pub fn soft_delete_profile(
    conn: &rusqlite::Connection,
    now: &str,
    id: &str,
) -> Result<(), rusqlite::Error> {
    conn.execute(
        "UPDATE profiles SET deleted_at = ?1, updated_at = ?1 WHERE id = ?2 AND deleted_at IS NULL",
        rusqlite::params![now, id],
    )?;
    Ok(())
}
/// Puts a backed-up note over the stored row and undeletes it.
pub fn restore_note(
    conn: &rusqlite::Connection,
    title: &str,
    content: &str,
    tags_json: &str,
    updated_at: &str,
    visibility: &str,
    id: &str,
) -> Result<(), rusqlite::Error> {
    conn.execute(
        "UPDATE notes SET title = ?1, content = ?2, tags = ?3, rev = rev + 1, updated_at = ?4, visibility = ?5, deleted_at = NULL WHERE id = ?6",
        rusqlite::params![title, content, tags_json, updated_at, visibility, id],
    )?;
    Ok(())
}

/// Puts a backed-up profile over the stored row and undeletes it. The PIN stays as stored.
pub fn restore_profile(
    conn: &rusqlite::Connection,
    name: &str,
    role: &str,
    avatar: &Option<String>,
    updated_at: &str,
    id: &str,
) -> Result<(), rusqlite::Error> {
    conn.execute(
        "UPDATE profiles SET name = ?1, role = ?2, avatar = ?3, rev = rev + 1, updated_at = ?4, deleted_at = NULL WHERE id = ?5",
        rusqlite::params![name, role, avatar, updated_at, id],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn test_sync_changelog() {
        let conn = Connection::open_in_memory().unwrap();
        create_changelog_triggers(&conn).unwrap();
        write_change_log(&conn, "note", "n_123", "INSERT").unwrap();
        let ct: i64 = conn
            .query_row("SELECT COUNT(*) FROM sync_changelog", [], |r| r.get(0))
            .unwrap();
        assert_eq!(ct, 1);
    }
}
