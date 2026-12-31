//! The `vault_documents` table: the documents a user writes in the encrypted vault.
//!
//! The table is created on demand rather than by a numbered migration, so a vault that has never
//! held a document may not have it yet. Call [`ensure_table`] before touching it.

use crate::error::{CafError, DbError};
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VaultDocumentRecord {
    pub id: String,
    pub title: String,
    pub content: String,
    /// JSON array, exactly as stored.
    pub tags: String,
    pub rev: i64,
    pub created_at: String,
    pub updated_at: String,
    pub owner_profile_id: String,
}

fn db_err(e: rusqlite::Error) -> CafError {
    CafError::Db(DbError::Generic(e.to_string()))
}

pub fn ensure_table(conn: &Connection) -> Result<(), CafError> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS vault_documents (
            id TEXT PRIMARY KEY,
            title TEXT NOT NULL,
            content TEXT NOT NULL,
            tags TEXT NOT NULL DEFAULT '[]',
            rev INTEGER NOT NULL DEFAULT 1,
            created_at TEXT NOT NULL DEFAULT (datetime('now')),
            updated_at TEXT NOT NULL DEFAULT (datetime('now')),
            owner_profile_id TEXT NOT NULL DEFAULT 'default'
        );",
    )
    .map_err(db_err)
}

/// Every document of every profile, for the backup.
pub fn list_all(conn: &Connection) -> Result<Vec<VaultDocumentRecord>, CafError> {
    ensure_table(conn)?;
    let mut stmt = conn
        .prepare(
            "SELECT id, title, content, tags, rev, created_at, updated_at, owner_profile_id
             FROM vault_documents ORDER BY created_at, id",
        )
        .map_err(db_err)?;
    let rows = stmt
        .query_map([], |row| {
            Ok(VaultDocumentRecord {
                id: row.get(0)?,
                title: row.get(1)?,
                content: row.get(2)?,
                tags: row.get(3)?,
                rev: row.get(4)?,
                created_at: row.get(5)?,
                updated_at: row.get(6)?,
                owner_profile_id: row.get(7)?,
            })
        })
        .map_err(db_err)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(db_err)
}

/// `plan.md` -> `plan (backup).md`
fn backup_title(title: &str) -> String {
    match title.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => format!("{stem} (backup).{ext}"),
        _ => format!("{title} (backup)"),
    }
}

/// Puts one backed-up document into the vault without ever overwriting what is there.
///
/// A document that no longer exists comes back under its own id. When the vault holds a
/// different version, that version stays and the backup is added next to it as "… (backup)".
/// The copy's id depends only on the document and the backup, so restoring the same file twice
/// does not pile up copies.
pub fn restore(
    conn: &Connection,
    doc: &VaultDocumentRecord,
    backup_timestamp: u64,
) -> Result<(), CafError> {
    let existing: Option<(String, String)> = conn
        .query_row(
            "SELECT title, content FROM vault_documents WHERE id = ?1",
            [&doc.id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .map_err(db_err)?;

    let (id, title) = match existing {
        None => (doc.id.clone(), doc.title.clone()),
        Some((title, content)) if title == doc.title && content == doc.content => return Ok(()),
        Some(_) => (
            format!("{}_backup_{backup_timestamp}", doc.id),
            backup_title(&doc.title),
        ),
    };

    conn.execute(
        "INSERT INTO vault_documents
            (id, title, content, tags, rev, created_at, updated_at, owner_profile_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
         ON CONFLICT(id) DO NOTHING",
        rusqlite::params![
            id,
            title,
            doc.content,
            doc.tags,
            doc.rev,
            doc.created_at,
            doc.updated_at,
            doc.owner_profile_id
        ],
    )
    .map_err(db_err)?;
    Ok(())
}
