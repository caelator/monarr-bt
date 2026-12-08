use async_trait::async_trait;
use monarr_bt_core::config::McpConfig;
use monarr_bt_core::{
    AddTransferRequest, DeletePolicy, ModuleDescriptor, ModuleId, MonarrError, Result,
    SecretString, TransferAction, TransferInfo,
};
use serde_json::Value;

/// Slim BitTorrent daemon control plane contract bridging the engine, HTTP/qBit routes,
/// and the standalone MCP JSON-RPC 2.0 server.
#[async_trait]
pub trait ControlPlane: Send + Sync {
    async fn status_json(&self) -> Result<Value>;
    async fn list_modules(&self) -> Vec<ModuleDescriptor>;
    async fn toggle_module(&self, id: ModuleId, enabled: bool) -> Result<ModuleDescriptor>;

    async fn require_module_enabled(&self, id: ModuleId) -> Result<()> {
        let _ = id;
        Ok(())
    }

    async fn require_any_module_enabled(&self, ids: &[ModuleId]) -> Result<()> {
        let _ = ids;
        Ok(())
    }

    async fn get_redacted_config(&self) -> Result<Value>;
    async fn patch_config(&self, patch: Value) -> Result<Value>;
    async fn live_mcp_config(&self) -> Option<McpConfig> {
        None
    }

    async fn list_transfers(&self) -> Result<Vec<TransferInfo>> {
        Err(MonarrError::ModuleNotCompiled(ModuleId::BtNative))
    }

    async fn add_transfer(&self, _req: AddTransferRequest) -> Result<TransferInfo> {
        Err(MonarrError::ModuleNotCompiled(ModuleId::BtNative))
    }

    async fn control_transfer(
        &self,
        _info_hash: &str,
        _action: TransferAction,
        _delete_policy: DeletePolicy,
    ) -> Result<()> {
        Err(MonarrError::ModuleNotCompiled(ModuleId::BtNative))
    }

    async fn blocklist_transfer(&self, _info_hash: &str, _reason: &str) -> Result<Value> {
        Err(MonarrError::ModuleNotCompiled(ModuleId::BtNative))
    }

    async fn evaluate_queue_hygiene(&self, _dry_run: bool) -> Result<Value> {
        Err(MonarrError::ModuleNotCompiled(ModuleId::BtNative))
    }

    async fn activity_queue(&self) -> Result<Value> {
        Err(MonarrError::ModuleNotCompiled(ModuleId::BtNative))
    }

    async fn blocklist_list(&self, _item_id: Option<&str>) -> Result<Value> {
        Err(MonarrError::ModuleNotCompiled(ModuleId::BtNative))
    }

    async fn inspect_transfer(&self, _info_hash: &str) -> Result<Value> {
        Err(MonarrError::ModuleNotCompiled(ModuleId::BtNative))
    }

    async fn tune_transfer(&self, _info_hash: &str, _patch: Value) -> Result<Value> {
        Err(MonarrError::ModuleNotCompiled(ModuleId::BtNative))
    }

    async fn set_transfer_location(&self, _info_hash: &str, _path: &str) -> Result<Value> {
        Err(MonarrError::ModuleNotCompiled(ModuleId::BtNative))
    }

    async fn set_transfer_file_priority(
        &self,
        _info_hash: &str,
        _file_ids: Vec<usize>,
        _priority: u8,
    ) -> Result<Value> {
        Err(MonarrError::ModuleNotCompiled(ModuleId::BtNative))
    }

    async fn bind_transfer_files(&self, _info_hash: &str, _req: Value) -> Result<Value> {
        Err(MonarrError::ModuleNotCompiled(ModuleId::BtNative))
    }

    async fn edit_transfer_trackers(&self, _info_hash: &str, _req: Value) -> Result<Value> {
        Err(MonarrError::ModuleNotCompiled(ModuleId::BtNative))
    }

    async fn ban_transfer_peers(&self, _peers: Vec<String>) -> Result<Value> {
        Err(MonarrError::ModuleNotCompiled(ModuleId::BtNative))
    }

    async fn transfer_global_limits(&self, _update: Option<Value>) -> Result<Value> {
        Err(MonarrError::ModuleNotCompiled(ModuleId::BtNative))
    }

    async fn transfer_routing_status(&self) -> Result<Value> {
        Err(MonarrError::ModuleNotCompiled(ModuleId::BtNative))
    }

    async fn update_transfer_route(&self, _req: Value) -> Result<Value> {
        Err(MonarrError::ModuleNotCompiled(ModuleId::BtNative))
    }

    async fn migrate_transfers(&self, _req: Value) -> Result<Value> {
        Err(MonarrError::ModuleNotCompiled(ModuleId::BtExternal))
    }

    async fn bt_native_telemetry(&self) -> Result<Value> {
        Err(MonarrError::ModuleNotCompiled(ModuleId::BtNative))
    }

    async fn bt_native_set_strict_mode(&self, _enabled: bool) -> Result<Value> {
        Err(MonarrError::ModuleNotCompiled(ModuleId::BtNative))
    }

    async fn bt_native_dials_get(&self) -> Result<Value> {
        Err(MonarrError::ModuleNotCompiled(ModuleId::BtNative))
    }

    async fn bt_native_dials_patch(&self, _req: Value) -> Result<Value> {
        Err(MonarrError::ModuleNotCompiled(ModuleId::BtNative))
    }

    async fn bt_native_dials_commit(&self) -> Result<Value> {
        Err(MonarrError::ModuleNotCompiled(ModuleId::BtNative))
    }

    async fn bt_native_dials_rollback(&self) -> Result<Value> {
        Err(MonarrError::ModuleNotCompiled(ModuleId::BtNative))
    }

    async fn bt_native_telemetry_windows(&self) -> Result<Value> {
        Err(MonarrError::ModuleNotCompiled(ModuleId::BtNative))
    }

    async fn bt_native_diagnose(&self) -> Result<Value> {
        Err(MonarrError::ModuleNotCompiled(ModuleId::BtNative))
    }

    async fn bt_native_diagnose_torrent(&self, _info_hash: &str) -> Result<Value> {
        Err(MonarrError::ModuleNotCompiled(ModuleId::BtNative))
    }

    async fn bt_banned_ips(&self) -> Result<Value> {
        Err(MonarrError::ModuleNotCompiled(ModuleId::BtNative))
    }

    async fn bt_native_rl_control(&self, _req: Value) -> Result<Value> {
        Err(MonarrError::ModuleNotCompiled(ModuleId::BtNative))
    }

    async fn bt_piece_states(&self, _info_hash: &str) -> Result<Value> {
        Err(MonarrError::ModuleNotCompiled(ModuleId::BtNative))
    }

    async fn bt_list_categories(&self) -> Result<Value> {
        Err(MonarrError::ModuleNotCompiled(ModuleId::BtNative))
    }

    async fn bt_upsert_category(
        &self,
        _name: &str,
        _save_path: &str,
        _download_path: Option<&str>,
    ) -> Result<Value> {
        Err(MonarrError::ModuleNotCompiled(ModuleId::BtNative))
    }

    async fn bt_remove_categories(&self, _names: Vec<String>) -> Result<Value> {
        Err(MonarrError::ModuleNotCompiled(ModuleId::BtNative))
    }

    async fn bt_list_tags(&self) -> Result<Value> {
        Err(MonarrError::ModuleNotCompiled(ModuleId::BtNative))
    }

    async fn bt_create_tags(&self, _tags: Vec<String>) -> Result<Value> {
        Err(MonarrError::ModuleNotCompiled(ModuleId::BtNative))
    }

    async fn bt_delete_tags(&self, _tags: Vec<String>) -> Result<Value> {
        Err(MonarrError::ModuleNotCompiled(ModuleId::BtNative))
    }

    async fn bt_set_queue_priority(&self, _info_hash: &str, _op: &str) -> Result<Value> {
        Err(MonarrError::ModuleNotCompiled(ModuleId::BtNative))
    }

    async fn bt_rename_file(
        &self,
        _info_hash: &str,
        _old_path: &str,
        _new_path: &str,
    ) -> Result<Value> {
        Err(MonarrError::ModuleNotCompiled(ModuleId::BtNative))
    }

    async fn bt_rename_folder(
        &self,
        _info_hash: &str,
        _old_path: &str,
        _new_path: &str,
    ) -> Result<Value> {
        Err(MonarrError::ModuleNotCompiled(ModuleId::BtNative))
    }

    async fn bt_reannounce(&self, _info_hash: &str) -> Result<Value> {
        Err(MonarrError::ModuleNotCompiled(ModuleId::BtNative))
    }

    async fn bt_export_torrent(&self, _info_hash: &str) -> Result<Vec<u8>> {
        Err(MonarrError::ModuleNotCompiled(ModuleId::BtNative))
    }

    async fn bt_set_share_limits(
        &self,
        _info_hash: &str,
        _ratio_limit: Option<f64>,
        _seed_time_mins: Option<i64>,
    ) -> Result<Value> {
        Err(MonarrError::ModuleNotCompiled(ModuleId::BtNative))
    }

    async fn bt_set_file_priority(
        &self,
        _info_hash: &str,
        _file_indices: Vec<usize>,
        _prio: u8,
    ) -> Result<Value> {
        Err(MonarrError::ModuleNotCompiled(ModuleId::BtNative))
    }

    async fn bt_toggle_sequential(&self, _info_hash: &str) -> Result<Value> {
        Err(MonarrError::ModuleNotCompiled(ModuleId::BtNative))
    }

    async fn bt_toggle_first_last(&self, _info_hash: &str) -> Result<Value> {
        Err(MonarrError::ModuleNotCompiled(ModuleId::BtNative))
    }

    async fn bt_queue_prefs_get(&self) -> Result<Value> {
        Err(MonarrError::ModuleNotCompiled(ModuleId::BtNative))
    }

    async fn bt_queue_prefs_save(&self, _prefs: Value) -> Result<Value> {
        Err(MonarrError::ModuleNotCompiled(ModuleId::BtNative))
    }

    async fn mcp_audit_list(&self, _limit: usize) -> Result<Value> {
        Ok(serde_json::json!({ "items": [] }))
    }
}

/// Opaque authenticated caller context returned by [`McpHttpBridge::authorize_http_token`].
#[derive(Clone, Debug)]
pub struct McpHttpAuthContext {
    inner: std::sync::Arc<dyn std::any::Any + Send + Sync>,
}

impl McpHttpAuthContext {
    pub fn new<T: Send + Sync + 'static>(ctx: T) -> Self {
        Self {
            inner: std::sync::Arc::new(ctx),
        }
    }

    pub fn downcast_ref<T: 'static>(&self) -> Option<&T> {
        self.inner.downcast_ref::<T>()
    }

    pub fn downcast_arc<T: Send + Sync + 'static>(&self) -> Option<std::sync::Arc<T>> {
        std::sync::Arc::clone(&self.inner).downcast::<T>().ok()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum McpHttpAuthError {
    Unauthorized(String),
    ScopeDenied(String),
}

impl std::fmt::Display for McpHttpAuthError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unauthorized(msg) => write!(f, "unauthorized: {msg}"),
            Self::ScopeDenied(msg) => write!(f, "scope denied: {msg}"),
        }
    }
}

impl std::error::Error for McpHttpAuthError {}

#[async_trait]
pub trait McpHttpBridge: Send + Sync {
    fn auth_token(&self) -> Option<&SecretString>;
    fn max_message_bytes(&self) -> usize {
        24 * 1024 * 1024
    }
    async fn handle_jsonrpc_bytes(&self, body: &[u8]) -> Option<Value>;

    async fn authorize_http_token(
        &self,
        _token: &str,
    ) -> std::result::Result<Option<McpHttpAuthContext>, McpHttpAuthError> {
        Ok(None)
    }

    async fn handle_jsonrpc_bytes_with_auth(
        &self,
        body: &[u8],
        _auth: Option<McpHttpAuthContext>,
    ) -> Option<Value> {
        self.handle_jsonrpc_bytes(body).await
    }
}
