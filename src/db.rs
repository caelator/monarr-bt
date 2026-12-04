pub use rusqlite;

use crate::core_types::{InodeRecord, MonarrError, Result, TransferInfo};
use chrono::{DateTime, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

const SCHEMA_SQL: &str = "
CREATE TABLE IF NOT EXISTS schema_migrations (
    version INTEGER PRIMARY KEY,
    applied_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS inode_index (
    path TEXT PRIMARY KEY,
    dev INTEGER NOT NULL,
    ino INTEGER NOT NULL,
    nlink INTEGER NOT NULL,
    size_bytes INTEGER NOT NULL,
    partial_hash TEXT,
    source_transfer_hash TEXT,
    modified_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_inode_dev_ino ON inode_index(dev, ino);
CREATE INDEX IF NOT EXISTS idx_inode_size ON inode_index(size_bytes);

CREATE TABLE IF NOT EXISTS transfers (
    info_hash TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    backend TEXT NOT NULL,
    state TEXT NOT NULL,
    is_private INTEGER NOT NULL DEFAULT 1,
    tracker_domain TEXT,
    tracker_status TEXT,
    category TEXT,
    save_path TEXT NOT NULL,
    total_bytes INTEGER NOT NULL DEFAULT 0,
    downloaded_bytes INTEGER NOT NULL DEFAULT 0,
    uploaded_bytes INTEGER NOT NULL DEFAULT 0,
    ratio REAL NOT NULL DEFAULT 0.0,
    seed_time_secs INTEGER NOT NULL DEFAULT 0,
    added_at TEXT NOT NULL,
    completed_at TEXT,
    updated_at TEXT NOT NULL,
    tags_json TEXT NOT NULL DEFAULT '[]',
    info_hash_v2 TEXT,
    client_state TEXT,
    queue_position INTEGER,
    ratio_limit REAL,
    seeding_time_limit_mins INTEGER,
    inactive_seeding_time_limit_mins INTEGER,
    last_activity_at TEXT
);
CREATE INDEX IF NOT EXISTS idx_transfers_tracker ON transfers(tracker_domain);

CREATE TABLE IF NOT EXISTS transfer_bindings (
    id TEXT PRIMARY KEY,
    info_hash TEXT NOT NULL,
    catalog_item_id TEXT NOT NULL,
    node_ids_json TEXT NOT NULL DEFAULT '[]',
    indexer_id TEXT,
    release_title TEXT NOT NULL,
    grab_score INTEGER,
    grab_cf_score INTEGER,
    grab_explanation_json TEXT NOT NULL DEFAULT '{}',
    state TEXT NOT NULL DEFAULT 'snatched',
    hnr_protected INTEGER NOT NULL DEFAULT 0,
    blocklisted INTEGER NOT NULL DEFAULT 0,
    blocklist_reason TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    UNIQUE(info_hash, catalog_item_id)
);
CREATE INDEX IF NOT EXISTS idx_transfer_bindings_hash ON transfer_bindings(info_hash);
CREATE INDEX IF NOT EXISTS idx_transfer_bindings_item ON transfer_bindings(catalog_item_id);

CREATE TABLE IF NOT EXISTS kv_settings (
    key TEXT PRIMARY KEY,
    value_json TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS bt_categories (
    name TEXT PRIMARY KEY,
    save_path TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS bt_tags (
    tag TEXT PRIMARY KEY,
    created_at TEXT NOT NULL
);
";

struct ManagedConn {
    conn: Connection,
    is_file_backed: bool,
}

impl Drop for ManagedConn {
    fn drop(&mut self) {
        if self.is_file_backed {
            let _ = self
                .conn
                .execute_batch("PRAGMA optimize; PRAGMA wal_checkpoint(TRUNCATE);");
        }
    }
}

#[derive(Clone)]
pub struct Database {
    conn: Arc<Mutex<ManagedConn>>,
}

impl Database {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let conn = Connection::open(path).map_err(|e| MonarrError::Database(e.to_string()))?;
        Self::configure_and_migrate(conn, true)
    }

    pub fn open_in_memory() -> Result<Self> {
        let conn =
            Connection::open_in_memory().map_err(|e| MonarrError::Database(e.to_string()))?;
        Self::configure_and_migrate(conn, false)
    }

    fn configure_and_migrate(conn: Connection, is_file_backed: bool) -> Result<Self> {
        if is_file_backed {
            // Acquire EXCLUSIVE locking before entering WAL so SQLite never exposes a
            // shared `-shm` file to incompatible external tools on the host.
            conn.execute_batch("PRAGMA locking_mode = EXCLUSIVE;")
                .map_err(|e| MonarrError::Database(format!("exclusive lock setup failed: {e}")))?;
        }

        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = FULL;
             PRAGMA foreign_keys = ON;
             PRAGMA busy_timeout = 5000;
             PRAGMA temp_store = MEMORY;
             PRAGMA cache_size = -4000;
             PRAGMA mmap_size = 0;
             PRAGMA journal_size_limit = 8388608;",
        )
        .map_err(|e| MonarrError::Database(format!("pragma setup failed: {e}")))?;

        if is_file_backed {
            let mut stmt = conn
                .prepare("PRAGMA quick_check(1);")
                .map_err(|e| MonarrError::Database(format!("quick_check prepare failed: {e}")))?;
            let rows = stmt
                .query_map([], |row| row.get::<_, String>(0))
                .map_err(|e| MonarrError::Database(format!("quick_check query failed: {e}")))?;
            let mut issues = Vec::new();
            for row in rows {
                let msg = row.map_err(|e| MonarrError::Database(e.to_string()))?;
                if !msg.eq_ignore_ascii_case("ok") {
                    issues.push(msg);
                }
            }
            if !issues.is_empty() {
                let joined = issues.join("; ");
                tracing::error!(
                    detail = %joined,
                    "SQLite quick_check detected database corruption; run offline recovery before further writes"
                );
            }
        }

        let db = Self {
            conn: Arc::new(Mutex::new(ManagedConn {
                conn,
                is_file_backed,
            })),
        };
        db.run_migrations()?;
        Ok(db)
    }

    fn run_migrations(&self) -> Result<()> {
        let guard = self
            .conn
            .lock()
            .map_err(|_| MonarrError::Database("db mutex poisoned".into()))?;
        let conn = &guard.conn;
        conn.execute_batch(SCHEMA_SQL)
            .map_err(|e| MonarrError::Database(format!("schema bootstrap failed: {e}")))?;

        ensure_table_columns(
            conn,
            "transfers",
            &[
                (
                    "tags_json",
                    "ALTER TABLE transfers ADD COLUMN tags_json TEXT NOT NULL DEFAULT '[]'",
                ),
                (
                    "info_hash_v2",
                    "ALTER TABLE transfers ADD COLUMN info_hash_v2 TEXT",
                ),
                (
                    "client_state",
                    "ALTER TABLE transfers ADD COLUMN client_state TEXT",
                ),
                (
                    "queue_position",
                    "ALTER TABLE transfers ADD COLUMN queue_position INTEGER",
                ),
                (
                    "ratio_limit",
                    "ALTER TABLE transfers ADD COLUMN ratio_limit REAL",
                ),
                (
                    "seeding_time_limit_mins",
                    "ALTER TABLE transfers ADD COLUMN seeding_time_limit_mins INTEGER",
                ),
                (
                    "inactive_seeding_time_limit_mins",
                    "ALTER TABLE transfers ADD COLUMN inactive_seeding_time_limit_mins INTEGER",
                ),
                (
                    "last_activity_at",
                    "ALTER TABLE transfers ADD COLUMN last_activity_at TEXT",
                ),
            ],
        )?;

        let applied: Option<i64> = conn
            .query_row(
                "SELECT version FROM schema_migrations WHERE version = 1",
                [],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| MonarrError::Database(e.to_string()))?;
        if applied.is_none() {
            conn.execute(
                "INSERT INTO schema_migrations (version, applied_at) VALUES (1, ?1)",
                params![Utc::now().to_rfc3339()],
            )
            .map_err(|e| MonarrError::Database(e.to_string()))?;
        }
        Ok(())
    }

    pub async fn with_conn<F, T>(&self, f: F) -> Result<T>
    where
        F: FnOnce(&mut Connection) -> Result<T> + Send + 'static,
        T: Send + 'static,
    {
        let conn = Arc::clone(&self.conn);
        tokio::task::spawn_blocking(move || {
            let mut guard = conn
                .lock()
                .map_err(|_| MonarrError::Database("db mutex poisoned".into()))?;
            f(&mut guard.conn)
        })
        .await
        .map_err(|e| MonarrError::Database(format!("blocking db task failed: {e}")))?
    }

    pub async fn upsert_transfer(&self, t: &TransferInfo) -> Result<()> {
        let t = t.clone();
        self.with_conn(move |conn| {
            conn.execute(
                "INSERT INTO transfers (info_hash, name, backend, state, is_private, tracker_domain, tracker_status, category, save_path, total_bytes, downloaded_bytes, uploaded_bytes, ratio, seed_time_secs, added_at, completed_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)
                 ON CONFLICT(info_hash) DO UPDATE SET
                   name = excluded.name,
                   backend = excluded.backend,
                   state = excluded.state,
                   is_private = excluded.is_private,
                   tracker_domain = excluded.tracker_domain,
                   tracker_status = excluded.tracker_status,
                   category = excluded.category,
                   save_path = excluded.save_path,
                   total_bytes = excluded.total_bytes,
                   downloaded_bytes = excluded.downloaded_bytes,
                   uploaded_bytes = excluded.uploaded_bytes,
                   ratio = excluded.ratio,
                   seed_time_secs = excluded.seed_time_secs,
                   completed_at = excluded.completed_at,
                   updated_at = excluded.updated_at",
                params![
                    t.info_hash,
                    t.name,
                    t.backend.to_string(),
                    format!("{:?}", t.state),
                    i64::from(t.is_private),
                    t.tracker_domain,
                    t.tracker_status,
                    t.category,
                    t.save_path.to_string_lossy().as_ref(),
                    t.total_bytes as i64,
                    t.downloaded_bytes as i64,
                    t.uploaded_bytes as i64,
                    t.ratio,
                    t.seed_time_secs as i64,
                    t.added_at.to_rfc3339(),
                    t.completed_at.map(|d| d.to_rfc3339()),
                    Utc::now().to_rfc3339(),
                ],
            )
            .map_err(|e| MonarrError::Database(e.to_string()))?;
            Ok(())
        })
        .await
    }

    pub async fn upsert_inode(&self, rec: &InodeRecord) -> Result<()> {
        let rec = rec.clone();
        self.with_conn(move |conn| {
            conn.execute(
                "INSERT INTO inode_index (path, dev, ino, nlink, size_bytes, partial_hash, source_transfer_hash, modified_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                 ON CONFLICT(path) DO UPDATE SET
                   dev = excluded.dev,
                   ino = excluded.ino,
                   nlink = excluded.nlink,
                   size_bytes = excluded.size_bytes,
                   partial_hash = COALESCE(excluded.partial_hash, inode_index.partial_hash),
                   source_transfer_hash = COALESCE(excluded.source_transfer_hash, inode_index.source_transfer_hash),
                   modified_at = excluded.modified_at",
                params![
                    rec.path.to_string_lossy().as_ref(),
                    rec.dev as i64,
                    rec.ino as i64,
                    rec.nlink as i64,
                    rec.size_bytes as i64,
                    rec.partial_hash,
                    rec.source_transfer_hash,
                    rec.modified_at.to_rfc3339(),
                ],
            )
            .map_err(|e| MonarrError::Database(e.to_string()))?;
            Ok(())
        })
        .await
    }

    pub async fn find_inodes_by_dev_ino(&self, dev: u64, ino: u64) -> Result<Vec<InodeRecord>> {
        self.with_conn(move |conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT path, dev, ino, nlink, size_bytes, partial_hash, source_transfer_hash, modified_at
                     FROM inode_index WHERE dev = ?1 AND ino = ?2",
                )
                .map_err(|e| MonarrError::Database(e.to_string()))?;
            let rows = stmt
                .query_map(params![dev as i64, ino as i64], |row| {
                    let mod_str: String = row.get(7)?;
                    Ok(InodeRecord {
                        path: PathBuf::from(row.get::<_, String>(0)?),
                        dev: row.get::<_, i64>(1)?.max(0) as u64,
                        ino: row.get::<_, i64>(2)?.max(0) as u64,
                        nlink: row.get::<_, i64>(3)?.max(0) as u64,
                        size_bytes: row.get::<_, i64>(4)?.max(0) as u64,
                        partial_hash: row.get(5)?,
                        source_transfer_hash: row.get(6)?,
                        modified_at: DateTime::parse_from_rfc3339(&mod_str)
                            .map(|d| d.with_timezone(&Utc))
                            .unwrap_or_else(|_| Utc::now()),
                    })
                })
                .map_err(|e| MonarrError::Database(e.to_string()))?;
            let mut out = Vec::new();
            for r in rows {
                out.push(r.map_err(|e| MonarrError::Database(e.to_string()))?);
            }
            Ok(out)
        })
        .await
    }

    pub async fn remove_inode(&self, path: &Path) -> Result<()> {
        let path_str = path.to_string_lossy().to_string();
        self.with_conn(move |conn| {
            conn.execute("DELETE FROM inode_index WHERE path = ?1", params![path_str])
                .map_err(|e| MonarrError::Database(e.to_string()))?;
            Ok(())
        })
        .await
    }
}

fn existing_table_columns(conn: &Connection, table: &str) -> Result<HashSet<String>> {
    let mut existing = HashSet::new();
    let mut stmt = conn
        .prepare(&format!("PRAGMA table_info({table})"))
        .map_err(|e| MonarrError::Database(e.to_string()))?;
    let rows = stmt
        .query_map([], |row| row.get::<_, String>(1))
        .map_err(|e| MonarrError::Database(e.to_string()))?;
    for col in rows {
        existing.insert(col.map_err(|e| MonarrError::Database(e.to_string()))?);
    }
    Ok(existing)
}

fn ensure_table_columns(conn: &Connection, table: &str, cols: &[(&str, &str)]) -> Result<()> {
    let existing = existing_table_columns(conn, table)?;
    for (col, ddl) in cols {
        if !existing.contains(*col) {
            conn.execute(ddl, [])
                .map_err(|e| MonarrError::Database(format!("{table}.{col} migration failed: {e}")))?;
        }
    }
    Ok(())
}
