#![forbid(unsafe_code)]

use clap::{Parser, Subcommand};
use monarr_bt::core_types::config::{BtNativeConfig, PrivateTrackerMode};
use monarr_bt::core_types::{EventBus, Module};
use monarr_bt::db::Database;
use monarr_bt::metainfo::TorrentMetainfo;
use monarr_bt::policy::{
    generate_honest_peer_id, validate_honest_user_agent, SwarmPolicy,
};
use monarr_bt::storage::StorageEngine;
use monarr_bt::NativeBtEngine;
use serde::Serialize;
use std::path::{Path, PathBuf};
use tokio_util::sync::CancellationToken;
use tracing::{error, info};

#[derive(Debug, Parser)]
#[command(
    name = "monarr-bt",
    version,
    about = "Memory-safe, BEP-27 fail-closed pure-Rust BitTorrent engine and CLI"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Write a documented safe-by-default TOML configuration file.
    InitConfig {
        #[arg(short, long, default_value = "monarr-bt.toml")]
        output: PathBuf,
        #[arg(long)]
        force: bool,
    },
    /// Parse a .torrent file and print infohashes, BEP-27 private flag, derived SwarmPolicy, and file tree JSON.
    Inspect {
        torrent_file: PathBuf,
        #[arg(short, long)]
        config: Option<PathBuf>,
    },
    /// Audit protocol identity, feature flags, and live BEP-27 / compliance invariants.
    Audit {
        #[arg(short, long)]
        config: Option<PathBuf>,
    },
    /// Run the BitTorrent engine daemon until Ctrl-C / SIGTERM (cleanly dispatching event=stopped).
    Serve {
        #[arg(short, long)]
        config: Option<PathBuf>,
        #[arg(long, default_value = "bt-state.db")]
        db: PathBuf,
    },
}

#[derive(Serialize)]
struct InspectFileEntry {
    path: String,
    length: u64,
    is_padding: bool,
}

#[derive(Serialize)]
struct InspectReport {
    name: String,
    protocol_version: String,
    info_hash_v1: String,
    info_hash_v2: Option<String>,
    total_size_bytes: u64,
    piece_length_bytes: u64,
    piece_count: usize,
    private_flag: bool,
    announce: Option<String>,
    announce_tiers: usize,
    derived_policy: SwarmPolicy,
    files: Vec<InspectFileEntry>,
}

#[derive(Serialize)]
struct AuditOutput {
    user_agent: String,
    user_agent_valid: bool,
    peer_id_prefix: String,
    peer_id_prefix_valid: bool,
    bt_public_discovery_compiled: bool,
    private_tracker_mode: PrivateTrackerMode,
    strict_whitelist_domains: Vec<String>,
    approved_private_trackers: Vec<String>,
    compliance_audit: monarr_bt::telemetry::BtComplianceAuditReport,
}

fn default_safe_config_toml() -> String {
    r#"# monarr-bt standalone configuration (safe-by-default)
listen_addr = "0.0.0.0:6881"
download_dir = "./bt-data/downloads"
resume_dir = "./bt-data/resume"
max_peers_per_torrent = 50

# Immutable honest client identity required for tracker whitelisting.
peer_id_prefix = "-MN0100-"
user_agent = "Monarr/0.1.0"

# Safe-by-default isolation: always_strict disables DHT, PEX, LSD, BEP-10, and WebSeeds engine-wide.
# Set to "auto" to allow public discovery when no private=1 torrent is active, or "public_allowed"
# for per-torrent BEP-27 isolation.
private_tracker_mode = "always_strict"
enable_dht_public = false
enable_pex_public = false
enable_lsd_public = false

announce_timeout_secs = 15
shutdown_announce_timeout_secs = 5
telemetry_interval_secs = 60
peer_turnover_interval_secs = 5
enable_utp = true
encryption_mode = "prefer"
default_share_limits_enabled = false

# Optional fail-closed domain interlocks:
# strict_whitelist_domains = ["strict.tracker.example"]
# approved_private_trackers = []
strict_whitelist_domains = []
approved_private_trackers = []
"#
    .to_string()
}

fn load_config(path: Option<&Path>) -> Result<BtNativeConfig, String> {
    let Some(cfg_path) = path else {
        return Ok(BtNativeConfig::default());
    };
    let raw = std::fs::read_to_string(cfg_path)
        .map_err(|e| format!("failed to read config '{}': {e}", cfg_path.display()))?;
    toml::from_str::<BtNativeConfig>(&raw)
        .map_err(|e| format!("failed to parse TOML '{}': {e}", cfg_path.display()))
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let cli = Cli::parse();
    let code = match run_cli(cli).await {
        Ok(c) => c,
        Err(e) => {
            error!(error = %e, "command failed");
            eprintln!("error: {e}");
            1
        }
    };
    if code != 0 {
        std::process::exit(code);
    }
}

async fn run_cli(cli: Cli) -> Result<i32, String> {
    match cli.command {
        Commands::InitConfig { output, force } => {
            if output.exists() && !force {
                return Err(format!(
                    "refusing to overwrite existing '{}' (pass --force to overwrite)",
                    output.display()
                ));
            }
            if let Some(parent) = output.parent() {
                if !parent.as_os_str().is_empty() {
                    std::fs::create_dir_all(parent)
                        .map_err(|e| format!("failed to create directory: {e}"))?;
                }
            }
            std::fs::write(&output, default_safe_config_toml())
                .map_err(|e| format!("failed to write '{}': {e}", output.display()))?;
            println!("wrote safe default config to {}", output.display());
            Ok(0)
        }
        Commands::Inspect {
            torrent_file,
            config,
        } => {
            let cfg = load_config(config.as_deref())?;
            let bytes = std::fs::read(&torrent_file).map_err(|e| {
                format!("failed to read torrent '{}': {e}", torrent_file.display())
            })?;
            let meta = TorrentMetainfo::from_bytes(&bytes)
                .map_err(|e| format!("failed to parse torrent metainfo: {e}"))?;
            let derived_policy = SwarmPolicy::derive(&meta, &cfg);
            let files = meta
                .files
                .iter()
                .map(|f| InspectFileEntry {
                    path: f.relative_path.to_string_lossy().into_owned(),
                    length: f.length,
                    is_padding: f.is_padding,
                })
                .collect();
            let report = InspectReport {
                name: meta.name.clone(),
                protocol_version: format!("{:?}", meta.protocol_version),
                info_hash_v1: meta.info_hash_v1_hex.clone(),
                info_hash_v2: meta.info_hash_v2_hex.clone(),
                total_size_bytes: meta.total_size,
                piece_length_bytes: meta.piece_length,
                piece_count: meta.total_piece_count(),
                private_flag: meta.is_private,
                announce: meta
                    .announce
                    .as_deref()
                    .map(monarr_bt::core_types::redact_url_secrets),
                announce_tiers: meta.announce_list.len(),
                derived_policy,
                files,
            };
            let json = serde_json::to_string_pretty(&report)
                .map_err(|e| format!("json serialize error: {e}"))?;
            println!("{json}");
            Ok(0)
        }
        Commands::Audit { config } => {
            let mut cfg = load_config(config.as_deref())?;
            let audit_tmp = if config.is_none() {
                let p = std::env::temp_dir().join(format!("monarr-bt-audit-{}", uuid::Uuid::new_v4()));
                cfg.download_dir = p.join("downloads");
                cfg.resume_dir = p.join("resume");
                Some(p)
            } else {
                None
            };
            let ua_ok = validate_honest_user_agent(&cfg.user_agent).is_ok();
            let pid_ok = generate_honest_peer_id(&cfg.peer_id_prefix).is_ok();
            let db = Database::open_in_memory().map_err(|e| e.to_string())?;
            let storage = StorageEngine::new(db.clone());
            let engine = NativeBtEngine::new(cfg.clone(), db, storage, EventBus::default())
                .map_err(|e| e.to_string())?;
            let snap = engine.telemetry_snapshot().await;
            let overall_ok = ua_ok && pid_ok && snap.compliance_audit.overall_compliant;

            let out = AuditOutput {
                user_agent: cfg.user_agent,
                user_agent_valid: ua_ok,
                peer_id_prefix: cfg.peer_id_prefix,
                peer_id_prefix_valid: pid_ok,
                bt_public_discovery_compiled: cfg!(feature = "bt-public-discovery"),
                private_tracker_mode: cfg.private_tracker_mode,
                strict_whitelist_domains: cfg.strict_whitelist_domains,
                approved_private_trackers: cfg.approved_private_trackers,
                compliance_audit: snap.compliance_audit,
            };
            if let Some(p) = audit_tmp {
                let _ = std::fs::remove_dir_all(p);
            }
            let json = serde_json::to_string_pretty(&out)
                .map_err(|e| format!("json serialize error: {e}"))?;
            println!("{json}");
            Ok(if overall_ok { 0 } else { 2 })
        }
        Commands::Serve { config, db: db_path } => {
            let cfg = load_config(config.as_deref())?;
            std::fs::create_dir_all(&cfg.download_dir)
                .map_err(|e| format!("failed to create download_dir: {e}"))?;
            std::fs::create_dir_all(&cfg.resume_dir)
                .map_err(|e| format!("failed to create resume_dir: {e}"))?;

            let db = Database::open(&db_path).map_err(|e| e.to_string())?;
            let storage = StorageEngine::new(db.clone());
            let engine = NativeBtEngine::new(cfg.clone(), db, storage, EventBus::default())
                .map_err(|e| e.to_string())?;

            info!(
                listen_addr = %cfg.listen_addr,
                user_agent = %cfg.user_agent,
                peer_id_prefix = %cfg.peer_id_prefix,
                private_tracker_mode = ?cfg.private_tracker_mode,
                bt_public_discovery = cfg!(feature = "bt-public-discovery"),
                db_path = %db_path.display(),
                "starting monarr-bt standalone engine with BEP-27 fail-closed isolation"
            );

            let cancel = CancellationToken::new();
            let sig_cancel = cancel.clone();
            tokio::spawn(async move {
                wait_for_shutdown_signal().await;
                info!("shutdown signal received; dispatching event=stopped announces");
                sig_cancel.cancel();
            });

            engine.run(cancel).await.map_err(|e| e.to_string())?;
            info!("monarr-bt shutdown complete");
            Ok(0)
        }
    }
}

async fn wait_for_shutdown_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal, SignalKind};
        let mut sigterm = signal(SignalKind::terminate()).ok();
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = async {
                if let Some(ref mut s) = sigterm {
                    let _ = s.recv().await;
                } else {
                    std::future::pending::<()>().await;
                }
            } => {}
        }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}
