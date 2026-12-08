use crate::error::{MonarrError, Result};
use crate::types::{
    AddTransferRequest, ClientVersionInfo, DeletePolicy, GlobalSpeedLimits, MigratedSeedStats,
    ModuleId, TorrentPeerBatch, TransferAction, TransferBackendKind, TransferDeltaCompletion,
    TransferDetailView, TransferFilePriority, TransferInfo, TransferTuningPatch,
};
use async_trait::async_trait;
use std::path::Path;
use tokio_util::sync::CancellationToken;

/// Core lifecycle contract implemented by daemon modules.
#[async_trait]
pub trait Module: Send + Sync {
    fn id(&self) -> ModuleId;
    fn display_name(&self) -> &'static str;
    fn description(&self) -> &'static str;

    /// Start background loops for this module until `cancel` is triggered.
    /// Returning `Ok(())` signals graceful completion.
    async fn run(&self, cancel: CancellationToken) -> Result<()>;

    /// Optional fast health check.
    async fn health_check(&self) -> Result<String> {
        Ok("ok".to_string())
    }
}

/// Unified BitTorrent transfer backend abstraction implemented by `NativeBtEngine`.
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

    async fn hydrate_transfer_details(&self, _transfers: &mut [TransferInfo]) -> Result<()> {
        Ok(())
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

    async fn poll_delta_completions(&self) -> Result<Vec<TransferDeltaCompletion>> {
        Ok(Vec::new())
    }

    async fn list_all_peers(&self) -> Result<Vec<TorrentPeerBatch>> {
        Ok(Vec::new())
    }
}
