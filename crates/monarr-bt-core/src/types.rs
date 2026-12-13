use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;

/// Canonical identifier for modular daemon capabilities.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ModuleId {
    Indexers,
    BtNative,
    BtExternal,
    Usenet,
    MediaTv,
    MediaMovies,
    MediaSubtitles,
    MediaFeeds,
    CrossSeed,
    Guardian,
    Racer,
    Transcode,
    Integrity,
    Collections,
    PolicySync,
    Requests,
    Retention,
    Notifications,
    LiveTv,
    Horizon,
    MediaServer,
    Plex,
    Web,
    Mcp,
}

impl ModuleId {
    pub const ALL: &'static [ModuleId] = &[
        ModuleId::Indexers,
        ModuleId::BtNative,
        ModuleId::BtExternal,
        ModuleId::Usenet,
        ModuleId::MediaTv,
        ModuleId::MediaMovies,
        ModuleId::MediaSubtitles,
        ModuleId::MediaFeeds,
        ModuleId::CrossSeed,
        ModuleId::Guardian,
        ModuleId::Racer,
        ModuleId::Transcode,
        ModuleId::Integrity,
        ModuleId::Collections,
        ModuleId::PolicySync,
        ModuleId::Requests,
        ModuleId::Retention,
        ModuleId::Notifications,
        ModuleId::LiveTv,
        ModuleId::Horizon,
        ModuleId::MediaServer,
        ModuleId::Plex,
        ModuleId::Web,
        ModuleId::Mcp,
    ];

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Indexers => "indexers",
            Self::BtNative => "bt-native",
            Self::BtExternal => "bt-external",
            Self::Usenet => "usenet",
            Self::MediaTv => "media-tv",
            Self::MediaMovies => "media-movies",
            Self::MediaSubtitles => "media-subtitles",
            Self::MediaFeeds => "media-feeds",
            Self::CrossSeed => "cross-seed",
            Self::Guardian => "guardian",
            Self::Racer => "racer",
            Self::Transcode => "transcode",
            Self::Integrity => "integrity",
            Self::Collections => "collections",
            Self::PolicySync => "policy-sync",
            Self::Requests => "requests",
            Self::Retention => "retention",
            Self::Notifications => "notifications",
            Self::LiveTv => "live-tv",
            Self::Horizon => "horizon",
            Self::MediaServer => "media-server",
            Self::Plex => "plex",
            Self::Web => "web",
            Self::Mcp => "mcp",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "indexers" | "prowlarr" => Some(Self::Indexers),
            "bt-native" | "bt_native" | "bt" => Some(Self::BtNative),
            "bt-external" | "bt_external" | "clients" => Some(Self::BtExternal),
            "usenet" | "nzb" => Some(Self::Usenet),
            "media-tv" | "media_tv" | "tv" | "sonarr" => Some(Self::MediaTv),
            "media-movies" | "media_movies" | "movies" | "radarr" => Some(Self::MediaMovies),
            "media-subtitles" | "media_subtitles" | "subtitles" | "bazarr" => {
                Some(Self::MediaSubtitles)
            }
            "media-feeds" | "media_feeds" | "feeds" | "pinchflat" | "podgrab" => {
                Some(Self::MediaFeeds)
            }
            "crossseed" | "cross-seed" | "cross_seed" => Some(Self::CrossSeed),
            "guardian" | "hnr" | "qbit_manage" | "cleanuperr" | "decluttarr" | "swaparr" => {
                Some(Self::Guardian)
            }
            "racer" | "autobrr" => Some(Self::Racer),
            "transcode" | "tdarr" | "unmanic" | "fileflows" => Some(Self::Transcode),
            "integrity" | "checkrr" => Some(Self::Integrity),
            "collections" | "kometa" | "pmm" => Some(Self::Collections),
            "policy-sync" | "policy_sync" | "recyclarr" | "profilarr" | "configarr" => {
                Some(Self::PolicySync)
            }
            "requests" | "seerr" | "overseerr" | "jellyseerr" => Some(Self::Requests),
            "retention" | "maintainerr" | "janitorr" => Some(Self::Retention),
            "notifications" | "notifiarr" => Some(Self::Notifications),
            "live-tv" | "live_tv" | "dispatcharr" | "tunarr" => Some(Self::LiveTv),
            "horizon" => Some(Self::Horizon),
            "mediaserver" | "media-server" | "media_server" | "stream" => Some(Self::MediaServer),
            "plex" | "pms" => Some(Self::Plex),
            "web" | "ui" => Some(Self::Web),
            "mcp" => Some(Self::Mcp),
            _ => None,
        }
    }
}

impl fmt::Display for ModuleId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModuleState {
    NotCompiled,
    Disabled,
    Starting,
    Running,
    Degraded,
    Stopping,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModuleDescriptor {
    pub id: ModuleId,
    pub display_name: String,
    pub description: String,
    pub compiled: bool,
    pub enabled: bool,
    pub state: ModuleState,
    pub last_error: Option<String>,
}

/// Hard ceiling (8 MiB) for `.torrent` payload downloads.
pub const DEFAULT_MAX_TORRENT_BYTES: usize = 8 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeletePolicy {
    /// Never unlink underlying files if `nlink > 1` or if another active transfer references the inode.
    SafeHardlink,
    /// Remove transfer entry from client/DB, always leave files untouched on disk.
    TorrentOnly,
    /// Explicitly delete transfer and underlying files regardless of hardlink count.
    ForceDelete,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransferBackendKind {
    NativeBt,
    Qbittorrent,
    Transmission,
    Usenet,
}

impl fmt::Display for TransferBackendKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self {
            Self::NativeBt => "native_bt",
            Self::Qbittorrent => "qbittorrent",
            Self::Transmission => "transmission",
            Self::Usenet => "usenet",
        };
        f.write_str(s)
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

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TransferFile {
    #[serde(default)]
    pub index: usize,
    pub path: PathBuf,
    pub size_bytes: u64,
    #[serde(default)]
    pub verified_bytes: u64,
    pub progress: f64,
    #[serde(default)]
    pub priority: TransferFilePriority,
}

/// Small live projection for inventory and properties requests. Missing counters
/// allow backends with partial telemetry to defer to the transfer snapshot.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct TransferInventoryStats {
    pub verified_bytes: Option<u64>,
    pub connected_peers: Option<u64>,
    pub candidate_peers: u64,
    pub seeders: u64,
    pub leechers: u64,
    pub total_pieces: u64,
    pub pieces_verified: u64,
    pub piece_size: u64,
    pub duplicate_block_bytes: u64,
    pub session_downloaded: Option<u64>,
    pub session_uploaded: Option<u64>,
    pub interval_secs: u64,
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

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct InodeStats {
    pub total_files: u64,
    pub unique_inodes: u64,
    pub shared_hardlink_files: u64,
    pub total_bytes: u64,
    pub unique_bytes: u64,
    pub saved_bytes: u64,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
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

    pub fn from_json_value(val: &serde_json::Value) -> Option<Self> {
        if let Some(n) = val.as_u64().and_then(|v| u8::try_from(v).ok()) {
            return Self::from_u8(n);
        }
        val.as_str()
            .and_then(|s| match s.trim().to_ascii_lowercase().as_str() {
                "0" | "skip" | "do_not_download" => Some(Self::DoNotDownload),
                "1" | "normal" => Some(Self::Normal),
                "6" | "high" => Some(Self::High),
                "7" | "maximal" => Some(Self::Maximal),
                _ => None,
            })
    }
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
pub struct TransferDeltaCompletion {
    pub info_hash: String,
    pub name: String,
    pub backend: TransferBackendKind,
    pub save_path: PathBuf,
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
pub struct DiskSpaceInfo {
    pub path: PathBuf,
    pub label: String,
    pub free_space_bytes: u64,
    pub total_space_bytes: u64,
    pub accessible: bool,
}
