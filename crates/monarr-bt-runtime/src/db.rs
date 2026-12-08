use chrono::{DateTime, Utc};
use monarr_bt_core::{InodeRecord, MonarrError, Result, TransferInfo};
use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub use rusqlite;

const SCHEMA_SQL: &str = r#"
CREATE TABLE IF NOT EXISTS schema_migrations (
    version INTEGER PRIMARY KEY,
    applied_at TEXT NOT NULL
);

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

CREATE TABLE IF NOT EXISTS mcp_audit_log (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    tool TEXT NOT NULL,
    action TEXT NOT NULL,
    dry_run INTEGER NOT NULL,
    confirmed INTEGER NOT NULL,
    outcome TEXT NOT NULL,
    detail TEXT NOT NULL,
    created_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_mcp_audit_created ON mcp_audit_log(created_at);

CREATE TABLE IF NOT EXISTS transfer_bindings (
    id TEXT PRIMARY KEY,
    info_hash TEXT NOT NULL,
    catalog_item_id TEXT NOT NULL,
    state TEXT NOT NULL DEFAULT 'snatched',
    blocklisted INTEGER NOT NULL DEFAULT 0,
    blocklist_reason TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_transfer_bindings_hash ON transfer_bindings(info_hash);
"#;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpAuditRow {
    pub id: i64,
    pub tool: String,
    pub action: String,
    pub dry_run: bool,
    pub confirmed: bool,
    pub outcome: String,
    pub detail: String,
    pub created_at: DateTime<Utc>,
}

const DB_ACTOR_HIGH_CAPACITY: usize = 128;
const DB_ACTOR_NORMAL_CAPACITY: usize = 256;
const DB_ACTOR_STACK_BYTES: usize = 1024 * 1024;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DatabaseOpenOptions {
    pub read_only: bool,
    pub allow_corrupt_readonly: bool,
}

struct ManagedConn {
    conn: Connection,
    is_file_backed: bool,
    read_only: bool,
    last_hold_ms: u128,
    last_caller: Option<&'static std::panic::Location<'static>>,
}

impl Drop for ManagedConn {
    fn drop(&mut self) {
        if self.is_file_backed && !self.read_only {
            let _ = self
                .conn
                .execute_batch("PRAGMA optimize; PRAGMA wal_checkpoint(TRUNCATE);");
        }
    }
}

struct DbJob {
    caller: &'static std::panic::Location<'static>,
    queued_at: std::time::Instant,
    op: Box<dyn FnOnce(&mut ManagedConn) + Send>,
}

struct DbActor {
    high_tx: Option<tokio::sync::mpsc::Sender<DbJob>>,
    normal_tx: Option<tokio::sync::mpsc::Sender<DbJob>>,
    join: Option<std::thread::JoinHandle<()>>,
}

impl Drop for DbActor {
    fn drop(&mut self) {
        self.high_tx.take();
        self.normal_tx.take();
        if let Some(handle) = self.join.take() {
            if std::thread::current().id() != handle.thread().id() {
                let _ = handle.join();
            }
        }
    }
}

impl DbActor {
    fn spawn(mut managed: ManagedConn) -> Result<Self> {
        use tokio::sync::mpsc::{self, error::TryRecvError};

        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .map_err(|e| MonarrError::Database(format!("db actor runtime init failed: {e}")))?;
        let (high_tx, mut high_rx) = mpsc::channel::<DbJob>(DB_ACTOR_HIGH_CAPACITY);
        let (normal_tx, mut normal_rx) = mpsc::channel::<DbJob>(DB_ACTOR_NORMAL_CAPACITY);

        let join = std::thread::Builder::new()
            .name("monarr-bt-db-actor".to_string())
            .stack_size(DB_ACTOR_STACK_BYTES)
            .spawn(move || {
                let mut high_open = true;
                let mut normal_open = true;

                loop {
                    let next = if high_open {
                        match high_rx.try_recv() {
                            Ok(job) => Some(job),
                            Err(TryRecvError::Empty) => None,
                            Err(TryRecvError::Disconnected) => {
                                high_open = false;
                                None
                            }
                        }
                    } else {
                        None
                    };

                    let next = match next {
                        Some(job) => Some(job),
                        None if normal_open => match normal_rx.try_recv() {
                            Ok(job) => Some(job),
                            Err(TryRecvError::Empty) => None,
                            Err(TryRecvError::Disconnected) => {
                                normal_open = false;
                                None
                            }
                        },
                        None => None,
                    };

                    let job = match next {
                        Some(job) => job,
                        None => match (high_open, normal_open) {
                            (false, false) => break,
                            (true, false) => match rt.block_on(high_rx.recv()) {
                                Some(job) => job,
                                None => {
                                    high_open = false;
                                    continue;
                                }
                            },
                            (false, true) => match rt.block_on(normal_rx.recv()) {
                                Some(job) => job,
                                None => {
                                    normal_open = false;
                                    continue;
                                }
                            },
                            (true, true) => {
                                enum Wake {
                                    High(Option<DbJob>),
                                    Normal(Option<DbJob>),
                                }
                                match rt.block_on(async {
                                    tokio::select! {
                                        biased;
                                        msg = high_rx.recv() => Wake::High(msg),
                                        msg = normal_rx.recv() => Wake::Normal(msg),
                                    }
                                }) {
                                    Wake::High(Some(job)) => job,
                                    Wake::High(None) => {
                                        high_open = false;
                                        continue;
                                    }
                                    Wake::Normal(Some(job)) => job,
                                    Wake::Normal(None) => {
                                        normal_open = false;
                                        continue;
                                    }
                                }
                            }
                        },
                    };

                    let wait_ms = job.queued_at.elapsed().as_millis();
                    if wait_ms >= 25 {
                        let fmt_loc = |loc: &std::panic::Location<'_>| {
                            format!("{}:{}:{}", loc.file(), loc.line(), loc.column())
                        };
                        let prev_caller = managed
                            .last_caller
                            .map_or_else(|| "none".to_string(), fmt_loc);
                        let waiter_caller = fmt_loc(job.caller);
                        tracing::warn!(
                            wait_ms,
                            prev_hold_ms = managed.last_hold_ms,
                            prev_caller = %prev_caller,
                            waiter_caller = %waiter_caller,
                            "monarr-bt-db actor queue contention detected"
                        );
                    }
                    let hold_started = std::time::Instant::now();
                    (job.op)(&mut managed);
                    let hold_ms = hold_started.elapsed().as_millis();
                    if hold_ms >= 25 {
                        tracing::warn!(
                            hold_ms,
                            caller = %format!("{}:{}:{}", job.caller.file(), job.caller.line(), job.caller.column()),
                            "monarr-bt-db slow query hold detected"
                        );
                    }
                    managed.last_hold_ms = hold_ms;
                    managed.last_caller = Some(job.caller);
                }
                drop(managed);
            })
            .map_err(|e| {
                MonarrError::Database(format!("failed spawning monarr-bt-db-actor: {e}"))
            })?;

        Ok(Self {
            high_tx: Some(high_tx),
            normal_tx: Some(normal_tx),
            join: Some(join),
        })
    }
}

fn ensure_table_columns(
    tx: &Transaction<'_>,
    label: &str,
    table: &str,
    columns: &[(&str, &str)],
) -> Result<()> {
    let mut stmt = tx
        .prepare(&format!("PRAGMA table_info({table});"))
        .map_err(|e| MonarrError::Database(format!("{label} table_info({table}) failed: {e}")))?;
    let existing: std::collections::HashSet<String> = stmt
        .query_map([], |row| row.get::<_, String>(1))
        .map_err(|e| MonarrError::Database(format!("{label} query_map({table}) failed: {e}")))?
        .collect::<std::result::Result<_, _>>()
        .map_err(|e| MonarrError::Database(format!("{label} collect({table}) failed: {e}")))?;
    drop(stmt);
    for &(col, alter_sql) in columns {
        if !existing.contains(col) {
            tx.execute_batch(alter_sql).map_err(|e| {
                MonarrError::Database(format!("{label} add column {table}.{col} failed: {e}"))
            })?;
        }
    }
    Ok(())
}

/// Thread-safe embedded SQLite database handle configured in exclusive WAL mode
/// (`PRAGMA locking_mode = EXCLUSIVE`, `PRAGMA synchronous = FULL`, zero `-shm`).
#[derive(Clone)]
pub struct Database {
    actor: Arc<DbActor>,
}

impl Database {
    pub fn open(path: &Path) -> Result<Self> {
        Self::open_with_options(path, DatabaseOpenOptions::default())
    }

    pub fn open_with_options(path: &Path, opts: DatabaseOpenOptions) -> Result<Self> {
        if opts.allow_corrupt_readonly && !opts.read_only {
            return Err(MonarrError::Database(
                "allow_corrupt_readonly requires read_only = true".into(),
            ));
        }
        if opts.read_only {
            let flags = rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY
                | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX;
            let conn = Connection::open_with_flags(path, flags)
                .map_err(|e| MonarrError::Database(e.to_string()))?;
            return Self::configure_and_migrate(conn, true, opts);
        }
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let conn = Connection::open(path).map_err(|e| MonarrError::Database(e.to_string()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
        }
        Self::configure_and_migrate(conn, true, opts)
    }

    pub fn open_in_memory() -> Result<Self> {
        let conn =
            Connection::open_in_memory().map_err(|e| MonarrError::Database(e.to_string()))?;
        Self::configure_and_migrate(conn, false, DatabaseOpenOptions::default())
    }

    fn verify_startup_quick_check(conn: &Connection) -> Result<()> {
        let mut issues = Vec::new();
        let query_res = (|| -> std::result::Result<(), rusqlite::Error> {
            let mut stmt = conn.prepare("PRAGMA quick_check(1);")?;
            let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
            for row in rows {
                let msg = row?;
                if !msg.eq_ignore_ascii_case("ok") {
                    issues.push(msg);
                }
            }
            Ok(())
        })();

        if let Err(err) = query_res {
            return Err(MonarrError::Database(format!(
                "SQLite quick_check detected corruption: {err}"
            )));
        }
        if !issues.is_empty() {
            return Err(MonarrError::Database(format!(
                "SQLite quick_check detected corruption: {}",
                issues.join("; ")
            )));
        }
        Ok(())
    }

    fn configure_and_migrate(
        mut conn: Connection,
        is_file_backed: bool,
        opts: DatabaseOpenOptions,
    ) -> Result<Self> {
        conn.set_prepared_statement_cache_capacity(128);

        if opts.read_only {
            conn.execute_batch(
                "PRAGMA query_only = ON;
                 PRAGMA busy_timeout = 5000;
                 PRAGMA temp_store = MEMORY;
                 PRAGMA cache_size = -12000;
                 PRAGMA mmap_size = 0;",
            )
            .map_err(|e| MonarrError::Database(format!("read-only pragma setup failed: {e}")))?;

            if is_file_backed && !opts.allow_corrupt_readonly {
                Self::verify_startup_quick_check(&conn)?;
            }
        } else {
            if is_file_backed {
                conn.execute_batch("PRAGMA locking_mode = EXCLUSIVE;")
                    .map_err(|e| {
                        MonarrError::Database(format!("exclusive lock setup failed: {e}"))
                    })?;
            }

            conn.execute_batch(
                "PRAGMA journal_mode = WAL;
                 PRAGMA synchronous = FULL;
                 PRAGMA foreign_keys = ON;
                 PRAGMA busy_timeout = 5000;
                 PRAGMA temp_store = MEMORY;
                 PRAGMA cache_size = -12000;
                 PRAGMA mmap_size = 0;
                 PRAGMA wal_autocheckpoint = 256;
                 PRAGMA journal_size_limit = 8388608;",
            )
            .map_err(|e| MonarrError::Database(format!("pragma setup failed: {e}")))?;

            if is_file_backed {
                Self::verify_startup_quick_check(&conn)?;
            }

            Self::run_migrations_on_conn(&mut conn)?;
            let _ = conn.execute_batch("PRAGMA analysis_limit = 0; PRAGMA optimize(0x10002);");
        }

        let actor = DbActor::spawn(ManagedConn {
            conn,
            is_file_backed,
            read_only: opts.read_only,
            last_hold_ms: 0,
            last_caller: None,
        })?;
        Ok(Self {
            actor: Arc::new(actor),
        })
    }

    fn run_migrations_on_conn(conn: &mut Connection) -> Result<()> {
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| MonarrError::Database(format!("migration tx begin failed: {e}")))?;
        tx.execute_batch(SCHEMA_SQL)
            .map_err(|e| MonarrError::Database(format!("schema init failed: {e}")))?;
        ensure_table_columns(
            &tx,
            "bt_ops_columns",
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
        tx.execute(
            "INSERT OR IGNORE INTO schema_migrations (version, applied_at) VALUES (1, ?1)",
            params![Utc::now().to_rfc3339()],
        )
        .map_err(|e| MonarrError::Database(format!("schema_migrations update failed: {e}")))?;
        tx.commit()
            .map_err(|e| MonarrError::Database(format!("migration tx commit failed: {e}")))?;
        Ok(())
    }

    #[track_caller]
    fn dispatch_lane<F, T>(
        &self,
        high_priority: bool,
        f: F,
    ) -> impl std::future::Future<Output = Result<T>> + Send + 'static
    where
        F: FnOnce(&mut ManagedConn) -> Result<T> + Send + 'static,
        T: Send + 'static,
    {
        let caller = std::panic::Location::caller();
        let actor = Arc::clone(&self.actor);
        async move {
            let tx = if high_priority {
                actor.high_tx.as_ref().cloned()
            } else {
                actor.normal_tx.as_ref().cloned()
            }
            .ok_or_else(|| MonarrError::Database("db actor closed".into()))?;
            let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
            let job = DbJob {
                caller,
                queued_at: std::time::Instant::now(),
                op: Box::new(move |managed: &mut ManagedConn| {
                    let res = f(managed);
                    let _ = reply_tx.send(res);
                }),
            };
            tx.send(job)
                .await
                .map_err(|_| MonarrError::Database("db actor channel closed".into()))?;
            reply_rx
                .await
                .map_err(|_| MonarrError::Database("db actor dropped reply".into()))?
        }
    }

    #[track_caller]
    pub fn with_conn<F, T>(
        &self,
        f: F,
    ) -> impl std::future::Future<Output = Result<T>> + Send + 'static
    where
        F: FnOnce(&mut Connection) -> Result<T> + Send + 'static,
        T: Send + 'static,
    {
        self.dispatch_lane(true, move |managed| f(&mut managed.conn))
    }

    #[track_caller]
    pub fn with_conn_background<F, T>(
        &self,
        f: F,
    ) -> impl std::future::Future<Output = Result<T>> + Send + 'static
    where
        F: FnOnce(&mut Connection) -> Result<T> + Send + 'static,
        T: Send + 'static,
    {
        self.dispatch_lane(false, move |managed| f(&mut managed.conn))
    }

    #[track_caller]
    pub fn with_conn_map<F, R, G, T>(
        &self,
        db_op: F,
        post_op: G,
    ) -> impl std::future::Future<Output = Result<T>> + Send + 'static
    where
        F: FnOnce(&mut Connection) -> Result<R> + Send + 'static,
        R: Send + 'static,
        G: FnOnce(R) -> Result<T> + Send + 'static,
        T: Send + 'static,
    {
        let fut = self.dispatch_lane(true, move |managed| db_op(&mut managed.conn));
        async move {
            let raw = fut.await?;
            post_op(raw)
        }
    }

    pub async fn journal_mode(&self) -> Result<String> {
        self.with_conn(|conn| {
            conn.query_row("PRAGMA journal_mode;", [], |row| row.get::<_, String>(0))
                .map_err(|e| MonarrError::Database(e.to_string()))
        })
        .await
    }

    pub async fn quick_check(&self) -> Result<Vec<String>> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare("PRAGMA quick_check;")
                .map_err(|e| MonarrError::Database(e.to_string()))?;
            let rows = stmt
                .query_map([], |row| row.get::<_, String>(0))
                .map_err(|e| MonarrError::Database(e.to_string()))?;
            let mut out = Vec::new();
            for r in rows {
                out.push(r.map_err(|e| MonarrError::Database(e.to_string()))?);
            }
            Ok(out)
        })
        .await
    }

    pub async fn checkpoint_truncate(&self) -> Result<(i64, i64, i64)> {
        self.with_conn(|conn| {
            conn.query_row("PRAGMA wal_checkpoint(TRUNCATE);", [], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, i64>(2)?,
                ))
            })
            .map_err(|e| MonarrError::Database(e.to_string()))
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
                   partial_hash = excluded.partial_hash,
                   source_transfer_hash = excluded.source_transfer_hash,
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
                .prepare_cached(
                    "SELECT path, dev, ino, nlink, size_bytes, partial_hash, source_transfer_hash, modified_at
                     FROM inode_index WHERE dev = ?1 AND ino = ?2",
                )
                .map_err(|e| MonarrError::Database(e.to_string()))?;
            let rows = stmt
                .query_map(params![dev as i64, ino as i64], |r| {
                    let mod_str: String = r.get(7)?;
                    Ok(InodeRecord {
                        path: PathBuf::from(r.get::<_, String>(0)?),
                        dev: r.get::<_, i64>(1)? as u64,
                        ino: r.get::<_, i64>(2)? as u64,
                        nlink: r.get::<_, i64>(3)? as u64,
                        size_bytes: r.get::<_, i64>(4)? as u64,
                        partial_hash: r.get(5)?,
                        source_transfer_hash: r.get(6)?,
                        modified_at: DateTime::parse_from_rfc3339(&mod_str)
                            .map(|d| d.with_timezone(&Utc))
                            .unwrap_or_else(|_| Utc::now()),
                    })
                })
                .map_err(|e| MonarrError::Database(e.to_string()))?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row.map_err(|e| MonarrError::Database(e.to_string()))?);
            }
            Ok(out)
        })
        .await
    }

    pub async fn remove_inode(&self, path: &Path) -> Result<()> {
        let p = path.to_string_lossy().to_string();
        self.with_conn(move |conn| {
            conn.execute("DELETE FROM inode_index WHERE path = ?1", params![p])
                .map_err(|e| MonarrError::Database(e.to_string()))?;
            Ok(())
        })
        .await
    }

    pub async fn upsert_transfer(&self, t: &TransferInfo) -> Result<()> {
        let t = t.clone();
        self.with_conn(move |conn| {
            let tags_json =
                serde_json::to_string(&t.tags).unwrap_or_else(|_| "[]".to_string());
            conn.execute(
                "INSERT INTO transfers (info_hash, name, backend, state, is_private, tracker_domain, tracker_status, category, save_path, total_bytes, downloaded_bytes, uploaded_bytes, ratio, seed_time_secs, added_at, completed_at, updated_at, tags_json, client_state, ratio_limit, seeding_time_limit_mins, inactive_seeding_time_limit_mins, last_activity_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23)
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
                   updated_at = excluded.updated_at,
                   tags_json = excluded.tags_json,
                   client_state = excluded.client_state,
                   ratio_limit = excluded.ratio_limit,
                   seeding_time_limit_mins = excluded.seeding_time_limit_mins,
                   inactive_seeding_time_limit_mins = excluded.inactive_seeding_time_limit_mins,
                   last_activity_at = excluded.last_activity_at",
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
                    tags_json,
                    t.client_state,
                    t.ratio_limit,
                    t.seeding_time_limit_mins,
                    t.inactive_seeding_time_limit_mins,
                    t.last_activity_at.map(|d| d.to_rfc3339()),
                ],
            )
            .map_err(|e| MonarrError::Database(e.to_string()))?;
            Ok(())
        })
        .await
    }

    pub async fn record_mcp_audit(
        &self,
        tool: &str,
        action: &str,
        dry_run: bool,
        confirmed: bool,
        outcome: &str,
        detail: &str,
    ) -> Result<()> {
        let tool = tool.to_string();
        let action = action.to_string();
        let outcome = outcome.to_string();
        let detail = detail.to_string();
        self.with_conn(move |conn| {
            conn.execute(
                "INSERT INTO mcp_audit_log (tool, action, dry_run, confirmed, outcome, detail, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    tool,
                    action,
                    i64::from(dry_run),
                    i64::from(confirmed),
                    outcome,
                    detail,
                    Utc::now().to_rfc3339(),
                ],
            )
            .map_err(|e| MonarrError::Database(e.to_string()))?;
            Ok(())
        })
        .await
    }

    pub async fn list_mcp_audit(&self, limit: usize) -> Result<Vec<McpAuditRow>> {
        let limit = i64::try_from(limit.clamp(1, 1000)).unwrap_or(100);
        self.with_conn(move |conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, tool, action, dry_run, confirmed, outcome, detail, created_at
                     FROM mcp_audit_log
                     ORDER BY id DESC
                     LIMIT ?1",
                )
                .map_err(|e| MonarrError::Database(e.to_string()))?;
            let rows = stmt
                .query_map(params![limit], |r| {
                    let created_raw: String = r.get(7)?;
                    let created_at = DateTime::parse_from_rfc3339(&created_raw)
                        .map(|d| d.with_timezone(&Utc))
                        .unwrap_or_else(|_| Utc::now());
                    Ok(McpAuditRow {
                        id: r.get(0)?,
                        tool: r.get(1)?,
                        action: r.get(2)?,
                        dry_run: r.get::<_, i64>(3)? != 0,
                        confirmed: r.get::<_, i64>(4)? != 0,
                        outcome: r.get(5)?,
                        detail: r.get(6)?,
                        created_at,
                    })
                })
                .map_err(|e| MonarrError::Database(e.to_string()))?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row.map_err(|e| MonarrError::Database(e.to_string()))?);
            }
            Ok(out)
        })
        .await
    }

    pub async fn set_kv(&self, key: &str, val: &serde_json::Value) -> Result<()> {
        let k = key.to_string();
        let v = serde_json::to_string(val).map_err(|e| MonarrError::Database(e.to_string()))?;
        self.with_conn(move |conn| {
            conn.execute(
                "INSERT INTO kv_settings (key, value_json, updated_at) VALUES (?1, ?2, ?3)
                 ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json, updated_at = excluded.updated_at",
                params![k, v, Utc::now().to_rfc3339()],
            )
            .map_err(|e| MonarrError::Database(e.to_string()))?;
            Ok(())
        })
        .await
    }

    pub async fn get_kv(&self, key: &str) -> Result<Option<serde_json::Value>> {
        let k = key.to_string();
        self.with_conn_map(
            move |conn| {
                let mut stmt = conn
                    .prepare_cached("SELECT value_json FROM kv_settings WHERE key = ?1")
                    .map_err(|e| MonarrError::Database(e.to_string()))?;
                stmt.query_row(params![k], |r| r.get::<_, String>(0))
                    .optional()
                    .map_err(|e| MonarrError::Database(e.to_string()))
            },
            |val| match val {
                Some(s) => serde_json::from_str(&s)
                    .map(Some)
                    .map_err(|e| MonarrError::Database(e.to_string())),
                None => Ok(None),
            },
        )
        .await
    }

    pub async fn mark_transfer_binding_blocklisted(
        &self,
        info_hash: &str,
        reason: &str,
    ) -> Result<usize> {
        let ih = info_hash.trim().to_ascii_lowercase();
        let reason = reason.to_string();
        self.with_conn(move |conn| {
            let updated = conn
                .execute(
                    "UPDATE transfer_bindings
                     SET blocklisted = 1, state = 'blocklisted', blocklist_reason = ?2, updated_at = ?3
                     WHERE info_hash = ?1",
                    params![ih, reason, Utc::now().to_rfc3339()],
                )
                .map_err(|e| MonarrError::Database(e.to_string()))?;
            Ok(updated)
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn exclusive_wal_and_kv_and_audit_roundtrip() {
        let tmp = tempfile::tempdir().unwrap();
        let db_path = tmp.path().join("bt-state.db");
        let db = Database::open(&db_path).unwrap();
        assert_eq!(db.journal_mode().await.unwrap().to_lowercase(), "wal");
        assert_eq!(db.quick_check().await.unwrap(), vec!["ok".to_string()]);
        assert!(
            !tmp.path().join("bt-state.db-shm").exists(),
            "EXCLUSIVE locking mode must not create a -shm file"
        );

        db.set_kv("test:key", &serde_json::json!({"ok": true}))
            .await
            .unwrap();
        assert_eq!(
            db.get_kv("test:key").await.unwrap(),
            Some(serde_json::json!({"ok": true}))
        );

        db.record_mcp_audit("monarr_bt_diagnose", "diagnose", false, true, "ok", "clean")
            .await
            .unwrap();
        let rows = db.list_mcp_audit(10).await.unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].tool, "monarr_bt_diagnose");
        let _ = db.checkpoint_truncate().await.unwrap();
    }
}
