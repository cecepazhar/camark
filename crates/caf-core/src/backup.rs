//! Encrypted JSON Vault Backup & Restore.
//! Exports all profiles, notes and vault documents as an encrypted JSON archive.

use crate::error::{CafError, DbError, VaultError};
use crate::notes::{self, NoteRecord};
use crate::profiles::{self, ProfileRecord};
use crate::session::{self, Session};
use crate::vault_documents::{self, VaultDocumentRecord};
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VaultBackupPayload {
    pub version: String,
    pub timestamp: u64,
    pub profiles: Vec<ProfileRecord>,
    pub notes: Vec<NoteRecord>,
    /// Absent in backups made before 1.2, which silently left these out.
    #[serde(default)]
    pub documents: Vec<VaultDocumentRecord>,
}

fn db_err(e: rusqlite::Error) -> CafError {
    CafError::Db(DbError::Generic(e.to_string()))
}

/// Notes as the backup sees them. Listing needs a session; the caller's own is put back
/// afterwards, so making a backup does not leave the app running as an owner.
fn list_notes_for_backup() -> Result<Vec<NoteRecord>, CafError> {
    let previous = session::get_current_session().ok();
    session::set_current_session(Session::new("backup-root", "owner"))?;
    let notes = notes::list_notes();
    match previous {
        Some(session) => session::set_current_session(session)?,
        None => session::clear_current_session()?,
    }
    notes
}

pub fn export_backup(passphrase: &str) -> Result<Vec<u8>, CafError> {
    if passphrase.len() < crate::vault::MIN_PASSWORD_LEN {
        return Err(CafError::Vault(VaultError::Generic(format!(
            "Backup passphrase minimal {} karakter",
            crate::vault::MIN_PASSWORD_LEN
        ))));
    }

    let profiles = profiles::list_profiles()?;
    let notes = list_notes_for_backup()?;
    let documents = vault_documents::list_all(&crate::db::open()?)?;

    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    let payload = VaultBackupPayload {
        version: crate::CORE_VERSION.to_string(),
        timestamp: now,
        profiles,
        notes,
        documents,
    };

    let json_bytes = serde_json::to_vec(&payload)
        .map_err(|e| CafError::Vault(VaultError::Generic(e.to_string())))?;

    let mut derived_key = [0u8; 32];
    let params = argon2::Params::new(64 * 1024, 3, 4, Some(32))
        .map_err(|e| CafError::Vault(VaultError::Generic(e.to_string())))?;
    let argon2 = argon2::Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, params);
    let salt = b"camark.vault.backup.salt.2026";
    argon2
        .hash_password_into(passphrase.as_bytes(), salt, &mut derived_key)
        .map_err(|e| CafError::Vault(VaultError::Generic(e.to_string())))?;

    let encrypted = crate::secret::encrypt_bytes(&derived_key, &json_bytes)?;
    use zeroize::Zeroize;
    derived_key.zeroize();
    Ok(encrypted.into_bytes())
}

pub fn import_backup(data: &[u8], passphrase: &str) -> Result<(), CafError> {
    let encrypted_str = std::str::from_utf8(data)
        .map_err(|e| CafError::Vault(VaultError::Generic(format!("Invalid backup data: {e}"))))?;

    let mut derived_key = [0u8; 32];
    let params = argon2::Params::new(64 * 1024, 3, 4, Some(32))
        .map_err(|e| CafError::Vault(VaultError::Generic(e.to_string())))?;
    let argon2 = argon2::Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, params);
    let salt = b"camark.vault.backup.salt.2026";
    argon2
        .hash_password_into(passphrase.as_bytes(), salt, &mut derived_key)
        .map_err(|e| CafError::Vault(VaultError::Generic(e.to_string())))?;

    let decrypted = crate::secret::decrypt_bytes(&derived_key, encrypted_str)
        .map_err(|_| CafError::Vault(VaultError::Generic("Password backup salah.".into())))?;

    let payload: VaultBackupPayload = serde_json::from_slice(&decrypted)
        .map_err(|e| CafError::Vault(VaultError::Generic(format!("Corrupt backup: {e}"))))?;

    // All or nothing: any error drops the transaction and leaves the vault as it was.
    let mut conn = crate::db::open()?;
    let tx = conn.transaction().map_err(db_err)?;
    vault_documents::ensure_table(&tx)?;
    for p in &payload.profiles {
        restore_profile(&tx, p)?;
    }
    for n in &payload.notes {
        restore_note(&tx, n)?;
    }
    for d in &payload.documents {
        vault_documents::restore(&tx, d, payload.timestamp)?;
    }
    tx.commit().map_err(db_err)
}

/// Whether the backup's version should replace the stored row: only when it is newer, or when
/// the row was deleted since. `stored` is `(updated_at, deleted_at)`.
fn backup_wins(stored: &(String, Option<String>), backup_updated_at: &str) -> bool {
    stored.1.is_some() || backup_updated_at > stored.0.as_str()
}

fn restore_profile(conn: &Connection, p: &ProfileRecord) -> Result<(), CafError> {
    let stored = conn
        .query_row(
            "SELECT updated_at, deleted_at FROM profiles WHERE id = ?1",
            [&p.id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(db_err)?;
    match stored {
        None => crate::sync::insert_profile(
            conn,
            &p.id,
            &p.name,
            &p.role,
            &p.avatar,
            // PIN hashes are never exported: a restored profile starts without a PIN.
            &None,
            p.rev,
            &p.created_at,
            &p.updated_at,
            &p.origin_device_id,
            &p.owner_profile_id,
        )
        .map_err(db_err),
        Some(stored) if backup_wins(&stored, &p.updated_at) => {
            crate::sync::restore_profile(conn, &p.name, &p.role, &p.avatar, &p.updated_at, &p.id)
                .map_err(db_err)
        }
        Some(_) => Ok(()),
    }
}

fn restore_note(conn: &Connection, n: &NoteRecord) -> Result<(), CafError> {
    let tags_json = serde_json::to_string(&n.tags)
        .map_err(|e| CafError::Vault(VaultError::Generic(e.to_string())))?;
    let stored = conn
        .query_row(
            "SELECT updated_at, deleted_at FROM notes WHERE id = ?1",
            [&n.id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(db_err)?;
    match stored {
        None => crate::sync::insert_note(
            conn,
            &n.id,
            &n.title,
            &n.content,
            &tags_json,
            n.rev,
            &n.created_at,
            &n.updated_at,
            &n.origin_device_id,
            &n.owner_profile_id,
            &n.visibility,
        )
        .map_err(db_err),
        Some(stored) if backup_wins(&stored, &n.updated_at) => crate::sync::restore_note(
            conn,
            &n.title,
            &n.content,
            &tags_json,
            &n.updated_at,
            &n.visibility,
            &n.id,
        )
        .map_err(db_err),
        Some(_) => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::isolated_data_dir;
    use crate::{db, vault};

    const MASTER: &str = "master-password-1";
    const PASSPHRASE: &str = "backup-passphrase-1";

    fn put_document(id: &str, title: &str, content: &str) {
        let conn = db::open().expect("open");
        vault_documents::ensure_table(&conn).expect("table");
        conn.execute(
            "INSERT INTO vault_documents (id, title, content, tags) VALUES (?1, ?2, ?3, '[\"a\"]')
             ON CONFLICT(id) DO UPDATE SET title = excluded.title, content = excluded.content",
            [id, title, content],
        )
        .expect("insert document");
    }

    fn documents() -> Vec<VaultDocumentRecord> {
        vault_documents::list_all(&db::open().expect("open")).expect("list")
    }

    fn execute(sql: &str) {
        db::open().expect("open").execute(sql, []).expect("execute");
    }

    /// A backup is only worth something if it restores into a vault that lost everything.
    #[test]
    fn backup_restores_everything_into_a_fresh_vault() {
        let (backup, before);
        {
            let _dir = isolated_data_dir("backup_source");
            vault::validate_password(MASTER).expect("init");
            put_document("doc_1", "rahasia.md", "# Isi rahasia\n\nñ 日本");
            put_document("doc_2", "kosong.md", "");
            session::set_current_session(Session::new("owner-1", "owner")).expect("session");
            notes::save_note(notes::NoteInput {
                id: None,
                title: "catatan".into(),
                content: "isi catatan".into(),
                tags: vec!["x".into()],
                visibility: None,
                owner_profile_id: "owner-1".into(),
            })
            .expect("note");
            profiles::save_profile(profiles::ProfileInput {
                id: None,
                name: "Budi".into(),
                role: "member".into(),
                avatar: None,
                pin: None,
            })
            .expect("profile");
            before = documents();
            backup = export_backup(PASSPHRASE).expect("export");
        }

        let _dir = isolated_data_dir("backup_target");
        vault::validate_password("another-master-2").expect("init");
        import_backup(&backup, PASSPHRASE).expect("import");

        assert_eq!(before.len(), 2);
        assert_eq!(documents(), before);
        let notes = list_notes_for_backup().expect("notes");
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].content, "isi catatan");
        assert!(
            profiles::list_profiles()
                .expect("profiles")
                .iter()
                .any(|p| p.name == "Budi")
        );
    }

    #[test]
    fn restore_keeps_newer_edits_and_adds_the_backup_as_a_copy() {
        let _dir = isolated_data_dir("backup_merge");
        vault::validate_password(MASTER).expect("init");
        put_document("same", "same.md", "unchanged");
        put_document("edited", "plan.md", "old");
        put_document("deleted", "gone.md", "bring me back");
        let backup = export_backup(PASSPHRASE).expect("export");

        put_document("edited", "plan.md", "new work");
        execute("DELETE FROM vault_documents WHERE id = 'deleted'");

        // Twice: the second restore must not add a second copy.
        import_backup(&backup, PASSPHRASE).expect("import");
        import_backup(&backup, PASSPHRASE).expect("import again");

        let mut got: Vec<_> = documents()
            .into_iter()
            .map(|d| (d.title, d.content))
            .collect();
        got.sort();
        let want = [
            ("gone.md", "bring me back"),
            ("plan (backup).md", "old"),
            ("plan.md", "new work"),
            ("same.md", "unchanged"),
        ];
        assert_eq!(got, want.map(|(t, c)| (t.to_string(), c.to_string())));
    }

    #[test]
    fn a_failing_item_is_reported_and_rolls_the_restore_back() {
        let _dir = isolated_data_dir("backup_rollback");
        vault::validate_password(MASTER).expect("init");
        put_document("a", "a.md", "a");
        put_document("b", "b.md", "b");
        let backup = export_backup(PASSPHRASE).expect("export");
        execute("DELETE FROM vault_documents");
        execute(
            "CREATE TRIGGER refuse_b BEFORE INSERT ON vault_documents WHEN new.id = 'b'
             BEGIN SELECT RAISE(ABORT, 'disk trouble'); END",
        );

        assert!(import_backup(&backup, PASSPHRASE).is_err());
        assert!(documents().is_empty(), "nothing may be half restored");
    }

    #[test]
    fn backup_does_not_change_the_session() {
        let _dir = isolated_data_dir("backup_session");
        vault::validate_password(MASTER).expect("init");
        let backup = export_backup(PASSPHRASE).expect("export");
        assert!(session::get_current_session().is_err());

        session::set_current_session(Session::new("kid", "child")).expect("session");
        export_backup(PASSPHRASE).expect("export");
        import_backup(&backup, PASSPHRASE).expect("import");
        let current = session::get_current_session().expect("session kept");
        assert_eq!(
            (current.profile_id.as_str(), current.role.as_str()),
            ("kid", "child")
        );
    }

    #[test]
    fn backups_without_documents_still_load() {
        let old = r#"{"version":"1.1.5","timestamp":1,"profiles":[],"notes":[]}"#;
        let payload: VaultBackupPayload = serde_json::from_str(old).expect("parse");
        assert!(payload.documents.is_empty());
    }
}
