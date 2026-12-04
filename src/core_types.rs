use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use thiserror::Error;
use tokio::sync::broadcast;
use tokio_util::sync::CancellationToken;

#[derive(Debug, Error)]
pub enum MonarrError {
    #[error("configuration error: {0}")]
    Config(String),

    #[error("database error: {0}")]
    Database(String),

    #[error("storage error: {0}")]
    Storage(String),

    #[error("protocol/policy violation: {0}")]
    Policy(String),

    #[error("transfer backend error ({backend}): {message}")]
    Transfer { backend: String, message: String },

    #[error("network error: {0}")]
    Network(String),

    #[error("parse error: {0}")]
    Parse(String),

    #[error("not found: {0}")]
    NotFound(String),

    #[error("rate limited: retry after {retry_after_ms}ms")]
    RateLimited { retry_after_ms: u64 },

    #[error("io error: {0}")]
    Io(#[from] std::io::Error),

    #[error("internal error: {0}")]
    Internal(String),
}

pub type Result<T> = std::result::Result<T, MonarrError>;

/// Redact passkeys, API keys, auth tokens, and userinfo from tracker URLs
/// before emitting them in logs, error messages, or telemetry responses.
pub fn redact_url_secrets(raw_url: &str) -> String {
    let Ok(mut parsed) = url::Url::parse(raw_url) else {
        return "[REDACTED_URL]".to_string();
    };

    if parsed.password().is_some() {
        let _ = parsed.set_password(Some("REDACTED"));
    }
    let uname = parsed.username();
    if !uname.is_empty()
        && (parsed.password().is_some()
            || (uname.len() >= 12
                && uname
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
                && (uname.len() >= 16
                    || uname.bytes().any(|b| b.is_ascii_digit())
                    || uname.contains('_')
                    || uname.contains('-'))))
    {
        let _ = parsed.set_username("REDACTED");
    }

    let sensitive_keys = [
        "apikey",
        "api_key",
        "apiuser",
        "api_user",
        "passkey",
        "authkey",
        "torrent_pass",
        "irckey",
        "irc_key",
        "rsskey",
        "rss_key",
        "token",
        "key",
        "secret",
        "client_secret",
        "password",
        "pid",
        "auth",
    ];
    let pairs: Vec<(String, String)> = parsed
        .query_pairs()
        .map(|(k, v)| {
            let kl = k.to_ascii_lowercase();
            if sensitive_keys.iter().any(|s| {
                kl == *s
                    || kl.contains("passkey")
                    || kl.contains("token")
                    || kl.contains("irckey")
                    || kl.contains("authkey")
                    || kl.contains("torrent_pass")
                    || kl.contains("rsskey")
                    || kl.contains("rss_key")
                    || kl.contains("apikey")
                    || kl.contains("api_key")
                    || kl.contains("apiuser")
                    || kl.contains("api_user")
                    || kl.contains("client_secret")
            }) {
                (k.into_owned(), "REDACTED".to_string())
            } else {
                (k.into_owned(), v.into_owned())
            }
        })
        .collect();
    if !pairs.is_empty() {
        let mut qp = parsed.query_pairs_mut();
        qp.clear();
        for (k, v) in pairs {
            qp.append_pair(&k, &v);
        }
    }

    if !parsed.scheme().eq_ignore_ascii_case("irc") {
        let redacted_segments: Vec<String> = parsed
            .path_segments()
            .map(|segs| {
                segs.map(|seg| {
                    if seg.len() >= 20
                        && seg
                            .chars()
                            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
                    {
                        "REDACTED_KEY".to_string()
                    } else {
                        seg.to_string()
                    }
                })
                .collect()
            })
            .unwrap_or_default();
        if !redacted_segments.is_empty() {
            parsed.set_path(&format!("/{}", redacted_segments.join("/")));
        }
    }

    parsed.to_string()
}

pub mod config {
    use serde::{Deserialize, Serialize};
    use std::path::PathBuf;

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
    #[serde(rename_all = "snake_case")]
    pub enum PrivateTrackerMode {
        /// Automatically engage global strict private mode (closing DHT/PEX/BEP-10)
        /// whenever any private=1 torrent is active.
        #[default]
        Auto,
        /// Always keep DHT, PEX, LSD, BEP-10, and WebSeeds hard-disabled engine-wide.
        AlwaysStrict,
        /// Allow public discovery (DHT/PEX) for non-private torrents while still enforcing
        /// BEP-27 isolation per private torrent.
        PublicAllowed,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum EncryptionMode {
        #[default]
        Prefer,
        Require,
        Allow,
        Disabled,
    }

    #[derive(Debug, Clone, Serialize, Deserialize)]
    #[serde(default)]
    pub struct BtNativeConfig {
        pub listen_addr: String,
        pub download_dir: PathBuf,
        pub resume_dir: PathBuf,
        pub max_peers_per_torrent: usize,
        pub peer_id_prefix: String,
        pub user_agent: String,
        /// Deprecated no-op field kept for config compatibility; BEP-27 `private=1` is always enforced.
        pub allow_private_override: bool,
        #[serde(default)]
        pub private_tracker_mode: PrivateTrackerMode,
        pub enable_dht_public: bool,
        pub enable_pex_public: bool,
        pub enable_lsd_public: bool,
        pub announce_timeout_secs: u64,
        pub shutdown_announce_timeout_secs: u64,
        /// Strict-whitelist private tracker domains blocked fail-closed unless also listed in `approved_private_trackers`.
        #[serde(default)]
        pub strict_whitelist_domains: Vec<String>,
        /// Explicit private tracker domains approved by tracker staff for `monarr-bt`.
        #[serde(default)]
        pub approved_private_trackers: Vec<String>,
        /// Interval in seconds between JSONL telemetry snapshots in `resume_dir/telemetry.jsonl`.
        #[serde(default = "default_bt_telemetry_interval_secs")]
        pub telemetry_interval_secs: u64,
        /// Outbound peer dial rate cap in connections/second (0 = unlimited).
        #[serde(default)]
        pub connection_speed_per_sec: u32,
        /// Maximum concurrent half-open outbound TCP+handshake dials (0 = unlimited).
        #[serde(default)]
        pub max_half_open_connections: usize,
        /// Outbound DHT UDP packet budget in bytes/second (0 = unlimited).
        #[serde(default)]
        pub dht_upload_rate_limit_bps: u64,
        /// Minimum interval in seconds between slow-peer turnover evictions.
        #[serde(default = "default_bt_peer_turnover_interval_secs")]
        pub peer_turnover_interval_secs: u64,
        /// Enable uTP (BEP-29) peer transport alongside TCP.
        #[serde(default = "default_true")]
        pub enable_utp: bool,
        /// MSE/PE protocol encryption policy.
        #[serde(default)]
        pub encryption_mode: EncryptionMode,
        /// Whether global default share limits are enabled.
        #[serde(default)]
        pub default_share_limits_enabled: bool,
    }

    fn default_true() -> bool {
        true
    }

    fn default_bt_telemetry_interval_secs() -> u64 {
        60
    }

    fn default_bt_peer_turnover_interval_secs() -> u64 {
        5
    }

    impl Default for BtNativeConfig {
        fn default() -> Self {
            Self {
                listen_addr: "0.0.0.0:6881".to_string(),
                download_dir: PathBuf::from("./bt-data/downloads"),
                resume_dir: PathBuf::from("./bt-data/resume"),
                max_peers_per_torrent: 50,
                peer_id_prefix: "-MN0100-".to_string(),
                user_agent: "Monarr/0.1.0".to_string(),
                allow_private_override: false,
                private_tracker_mode: PrivateTrackerMode::Auto,
                enable_dht_public: true,
                enable_pex_public: true,
                enable_lsd_public: false,
                announce_timeout_secs: 15,
                shutdown_announce_timeout_secs: 5,
                strict_whitelist_domains: Vec::new(),
                approved_private_trackers: Vec::new(),
                telemetry_interval_secs: default_bt_telemetry_interval_secs(),
                connection_speed_per_sec: 0,
                max_half_open_connections: 0,
                dht_upload_rate_limit_bps: 0,
                peer_turnover_interval_secs: default_bt_peer_turnover_interval_secs(),
                enable_utp: true,
                encryption_mode: EncryptionMode::Prefer,
                default_share_limits_enabled: false,
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ModuleId {
    BtNative,
}

impl ModuleId {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::BtNative => "bt-native",
        }
    }
}

impl fmt::Display for ModuleId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[async_trait]
pub trait Module: Send + Sync {
    fn id(&self) -> ModuleId;
    fn display_name(&self) -> &'static str;
    fn description(&self) -> &'static str;
    async fn run(&self, cancel: CancellationToken) -> Result<()>;
    async fn health_check(&self) -> Result<String> {
        Ok("ok".to_string())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeletePolicy {
    SafeHardlink,
    TorrentOnly,
    ForceDelete,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransferBackendKind {
    NativeBt,
}

impl fmt::Display for TransferBackendKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NativeBt => f.write_str("native_bt"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransferState {
    Queued,
    FetchingMetadata,
    Checking,
    Downloading,
    Seeding,
    Paused,
    Completed,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransferContentLayout {
    #[default]
    Original,
    Subfolder,
    NoSubfolder,
}

impl TransferContentLayout {
    pub fn as_qbit_str(&self) -> &'static str {
        match self {
            Self::Original => "Original",
            Self::Subfolder => "Subfolder",
            Self::NoSubfolder => "NoSubfolder",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "original" => Some(Self::Original),
            "subfolder" => Some(Self::Subfolder),
            "nosubfolder" | "no_subfolder" | "no-subfolder" => Some(Self::NoSubfolder),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub enum TransferFilePriority {
    DoNotDownload = 0,
    #[default]
    Normal = 1,
    High = 6,
    Maximal = 7,
}

impl TransferFilePriority {
    pub fn from_u8(v: u8) -> Option<Self> {
        match v {
            0 => Some(Self::DoNotDownload),
            1 => Some(Self::Normal),
            6 => Some(Self::High),
            7 => Some(Self::Maximal),
            _ => None,
        }
    }

    pub fn as_u8(self) -> u8 {
        self as u8
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransferFile {
    pub path: PathBuf,
    pub size_bytes: u64,
    pub progress: f64,
    #[serde(default)]
    pub priority: TransferFilePriority,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransferInfo {
    pub id: String,
    pub info_hash: String,
    pub name: String,
    pub backend: TransferBackendKind,
    pub state: TransferState,
    pub is_private: bool,
    pub tracker_domain: Option<String>,
    pub tracker_status: Option<String>,
    pub category: Option<String>,
    pub tags: Vec<String>,
    pub save_path: PathBuf,
    pub total_bytes: u64,
    pub downloaded_bytes: u64,
    pub uploaded_bytes: u64,
    pub download_rate_bps: u64,
    pub upload_rate_bps: u64,
    pub progress: f64,
    pub ratio: f64,
    pub seed_time_secs: u64,
    pub added_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
    pub files: Vec<TransferFile>,
    #[serde(default)]
    pub last_activity_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub ratio_limit: Option<f64>,
    #[serde(default)]
    pub seeding_time_limit_mins: Option<i64>,
    #[serde(default)]
    pub inactive_seeding_time_limit_mins: Option<i64>,
    #[serde(default)]
    pub client_state: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum TransferSource {
    Magnet(String),
    TorrentBytes(Vec<u8>),
    NzbBytes(Vec<u8>),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AddTransferRequest {
    pub source: TransferSource,
    pub save_path: Option<PathBuf>,
    pub category: Option<String>,
    pub tags: Vec<String>,
    pub paused: bool,
    pub skip_hash_check: bool,
    pub preferred_backend: Option<TransferBackendKind>,
    pub tracker_hint: Option<String>,
    #[serde(default)]
    pub auto_tmm: Option<bool>,
    #[serde(default)]
    pub content_layout: Option<TransferContentLayout>,
    #[serde(default)]
    pub preferred_backend_name: Option<String>,
    #[serde(default)]
    pub initial_file_priorities: Option<BTreeMap<usize, TransferFilePriority>>,
    #[serde(default)]
    pub ratio_limit: Option<f64>,
    #[serde(default)]
    pub seeding_time_limit_mins: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransferAction {
    Pause,
    Resume,
    Recheck,
    Remove,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClientVersionInfo {
    pub backend: TransferBackendKind,
    pub client_name: String,
    pub app_version: String,
    pub api_version: Option<String>,
    pub engine_version: Option<String>,
    pub read_only: bool,
    pub reachable: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransferPeerInfo {
    pub ip: String,
    pub port: u16,
    pub client: String,
    pub progress: f64,
    pub download_rate_bps: u64,
    pub upload_rate_bps: u64,
    pub downloaded_bytes: u64,
    pub uploaded_bytes: u64,
    pub flags: String,
    pub connection: String,
    pub country: Option<String>,
    #[serde(default)]
    pub rtt_ms: Option<u32>,
    #[serde(default)]
    pub is_inbound: Option<bool>,
    #[serde(default)]
    pub have_rx_count: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransferTrackerInfo {
    pub url: String,
    pub tier: Option<i64>,
    pub status: String,
    pub num_peers: Option<i64>,
    pub num_seeds: Option<i64>,
    pub num_leeches: Option<i64>,
    pub msg: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TransferTuningPatch {
    pub category: Option<String>,
    pub add_tags: Vec<String>,
    pub remove_tags: Vec<String>,
    pub download_limit_bps: Option<i64>,
    pub upload_limit_bps: Option<i64>,
    pub ratio_limit: Option<f64>,
    pub seeding_time_limit_mins: Option<i64>,
    pub inactive_seeding_time_limit_mins: Option<i64>,
    pub force_start: Option<bool>,
    pub super_seeding: Option<bool>,
    pub sequential_download: Option<bool>,
    pub first_last_piece_prio: Option<bool>,
    pub auto_tmm: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GlobalSpeedLimits {
    pub download_limit_bps: u64,
    pub upload_limit_bps: u64,
    pub alt_speed_enabled: bool,
    pub current_dl_rate_bps: u64,
    pub current_ul_rate_bps: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransferDetailView {
    pub info: TransferInfo,
    pub trackers: Vec<TransferTrackerInfo>,
    pub peers: Vec<TransferPeerInfo>,
    pub download_limit_bps: i64,
    pub upload_limit_bps: i64,
    pub ratio_limit: Option<f64>,
    pub seeding_time_limit_mins: Option<i64>,
    pub force_start: bool,
    pub sequential_download: bool,
    pub first_last_piece_prio: bool,
    pub super_seeding: bool,
    pub auto_tmm: bool,
    #[serde(default)]
    pub inactive_seeding_time_limit_mins: Option<i64>,
    #[serde(default)]
    pub inactive_seeding_secs: u64,
    #[serde(default)]
    pub last_activity_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub queue_position: Option<u32>,
    #[serde(default)]
    pub content_path: Option<PathBuf>,
    #[serde(default)]
    pub info_hash_v2: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MigratedSeedStats {
    pub downloaded_bytes: u64,
    pub uploaded_bytes: u64,
    pub seed_time_secs: u64,
    pub added_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TorrentPeerBatch {
    pub info_hash: String,
    pub name: String,
    pub backend: TransferBackendKind,
    pub state: TransferState,
    pub candidate_peers: usize,
    pub peers: Vec<TransferPeerInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InodeRecord {
    pub path: PathBuf,
    pub dev: u64,
    pub ino: u64,
    pub nlink: u64,
    pub size_bytes: u64,
    pub partial_hash: Option<String>,
    pub modified_at: DateTime<Utc>,
    pub source_transfer_hash: Option<String>,
}

#[async_trait]
pub trait TransferBackend: Send + Sync {
    fn kind(&self) -> TransferBackendKind;
    fn name(&self) -> &str;

    async fn list_transfers(&self) -> Result<Vec<TransferInfo>>;
    async fn get_transfer(&self, info_hash: &str) -> Result<Option<TransferInfo>>;
    async fn add_transfer(&self, req: AddTransferRequest) -> Result<TransferInfo>;
    async fn control_transfer(
        &self,
        info_hash: &str,
        action: TransferAction,
        delete_policy: DeletePolicy,
    ) -> Result<()>;
    async fn health_check(&self) -> Result<()>;

    async fn client_version(&self) -> Option<ClientVersionInfo> {
        None
    }

    async fn reannounce_transfer(&self, _info_hash: &str) -> Result<()> {
        Ok(())
    }

    async fn export_torrent(&self, _info_hash: &str) -> Result<Vec<u8>> {
        Err(MonarrError::Transfer {
            backend: self.name().into(),
            message: "export_torrent not supported".into(),
        })
    }

    async fn import_migrated_transfer(
        &self,
        req: AddTransferRequest,
        _seed_stats: Option<MigratedSeedStats>,
    ) -> Result<TransferInfo> {
        self.add_transfer(req).await
    }

    async fn inspect_transfer(&self, info_hash: &str) -> Result<TransferDetailView> {
        let info = self
            .get_transfer(info_hash)
            .await?
            .ok_or_else(|| MonarrError::NotFound(format!("transfer '{info_hash}' not found")))?;
        Ok(TransferDetailView {
            info,
            trackers: Vec::new(),
            peers: Vec::new(),
            download_limit_bps: 0,
            upload_limit_bps: 0,
            ratio_limit: None,
            seeding_time_limit_mins: None,
            force_start: false,
            sequential_download: false,
            first_last_piece_prio: false,
            super_seeding: false,
            auto_tmm: false,
            inactive_seeding_time_limit_mins: None,
            inactive_seeding_secs: 0,
            last_activity_at: None,
            queue_position: None,
            content_path: None,
            info_hash_v2: None,
        })
    }

    async fn disable_default_share_limits(&self) -> Result<()> {
        Ok(())
    }

    async fn tune_transfer(&self, _info_hash: &str, _patch: &TransferTuningPatch) -> Result<()> {
        Err(MonarrError::Transfer {
            backend: self.name().into(),
            message: "tune_transfer not supported".into(),
        })
    }

    async fn set_location(&self, _info_hash: &str, _new_path: &Path) -> Result<()> {
        Err(MonarrError::Transfer {
            backend: self.name().into(),
            message: "set_location not supported".into(),
        })
    }

    async fn set_file_priority(
        &self,
        _info_hash: &str,
        _file_ids: &[usize],
        _priority: TransferFilePriority,
    ) -> Result<()> {
        Err(MonarrError::Transfer {
            backend: self.name().into(),
            message: "set_file_priority not supported".into(),
        })
    }

    async fn edit_trackers(
        &self,
        _info_hash: &str,
        _add: &[String],
        _remove: &[String],
        _replace: Option<(&str, &str)>,
    ) -> Result<()> {
        Err(MonarrError::Transfer {
            backend: self.name().into(),
            message: "edit_trackers not supported".into(),
        })
    }

    async fn ban_peers(&self, _peers: &[String]) -> Result<()> {
        Err(MonarrError::Transfer {
            backend: self.name().into(),
            message: "ban_peers not supported".into(),
        })
    }

    async fn get_global_limits(&self) -> Result<GlobalSpeedLimits> {
        Err(MonarrError::Transfer {
            backend: self.name().into(),
            message: "get_global_limits not supported".into(),
        })
    }

    async fn set_global_limits(
        &self,
        _dl_bps: Option<u64>,
        _ul_bps: Option<u64>,
        _toggle_alt: Option<bool>,
    ) -> Result<GlobalSpeedLimits> {
        Err(MonarrError::Transfer {
            backend: self.name().into(),
            message: "set_global_limits not supported".into(),
        })
    }

    async fn list_all_peers(&self) -> Result<Vec<TorrentPeerBatch>> {
        Ok(Vec::new())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum MonarrEvent {
    TransferAdded {
        info_hash: String,
        name: String,
        backend: TransferBackendKind,
        at: DateTime<Utc>,
    },
    TransferCompleted {
        info_hash: String,
        name: String,
        backend: TransferBackendKind,
        save_path: PathBuf,
        at: DateTime<Utc>,
    },
    TransferShareLimitReached {
        info_hash: String,
        name: String,
        backend: TransferBackendKind,
        reason: String,
        ratio: f64,
        seed_time_secs: u64,
        inactive_secs: u64,
        at: DateTime<Utc>,
    },
}

pub const RECENT_HISTORY_CAP: usize = 64;

#[derive(Clone)]
pub struct EventBus {
    tx: broadcast::Sender<MonarrEvent>,
    recent: Arc<RwLock<VecDeque<MonarrEvent>>>,
}

impl EventBus {
    pub fn new(capacity: usize) -> Self {
        let (tx, _) = broadcast::channel(capacity.max(64));
        Self {
            tx,
            recent: Arc::new(RwLock::new(VecDeque::with_capacity(RECENT_HISTORY_CAP))),
        }
    }

    pub fn publish(&self, event: MonarrEvent) {
        if let Ok(mut buf) = self.recent.write() {
            while buf.len() >= RECENT_HISTORY_CAP {
                buf.pop_front();
            }
            buf.push_back(event.clone());
        }
        let _ = self.tx.send(event);
    }

    pub fn recent(&self, limit: usize) -> Vec<MonarrEvent> {
        if limit == 0 {
            return Vec::new();
        }
        let Ok(buf) = self.recent.read() else {
            return Vec::new();
        };
        buf.iter().rev().take(limit).cloned().collect()
    }

    pub fn subscribe(&self) -> broadcast::Receiver<MonarrEvent> {
        self.tx.subscribe()
    }
}

impl Default for EventBus {
    fn default() -> Self {
        Self::new(1024)
    }
}
