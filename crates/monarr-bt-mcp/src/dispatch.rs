use crate::McpServer;
use base64::Engine as _;
use monarr_bt_core::{
    AddTransferRequest, DeletePolicy, ModuleId, MonarrError, Result, TransferAction,
    TransferSource, TransferState,
};
use serde_json::{json, Value};

impl McpServer {
    pub(crate) async fn dispatch_tool(&self, name: &str, args: Value) -> Result<Value> {
        match name {
            "monarr_status" => self.control.status_json().await,
            "monarr_modules_list" => Ok(json!({ "modules": self.control.list_modules().await })),
            "monarr_module_toggle" => {
                let mod_str = args
                    .get("module")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| MonarrError::Parse("missing 'module' argument".into()))?;
                let enabled = args
                    .get("enabled")
                    .and_then(|v| v.as_bool())
                    .ok_or_else(|| MonarrError::Parse("missing 'enabled' boolean".into()))?;
                let action_desc = format!("toggle:{mod_str}={enabled}");
                self.check_read_only(name, &action_desc).await?;
                let id = ModuleId::parse(mod_str)
                    .ok_or_else(|| MonarrError::Parse(format!("unknown module '{mod_str}'")))?;
                match self.control.toggle_module(id, enabled).await {
                    Ok(desc) => {
                        self.audit(name, &action_desc, false, true, "ok", "module toggled")
                            .await;
                        Ok(serde_json::to_value(desc).unwrap_or_default())
                    }
                    Err(e) => {
                        self.audit(name, &action_desc, false, true, "error", &e.to_string())
                            .await;
                        Err(e)
                    }
                }
            }
            "monarr_config_get" => self.control.get_redacted_config().await,
            "monarr_config_patch" => {
                let patch = args
                    .get("patch")
                    .cloned()
                    .ok_or_else(|| MonarrError::Parse("missing 'patch' object".into()))?;
                let fingerprint = format!("config_patch:{patch}");
                self.check_read_only(name, "config_patch").await?;
                if let Some(preview) = self
                    .enforce_confirm_or_preview(
                        name,
                        &fingerprint,
                        &args,
                        "Re-invoke with confirm_token to execute this config patch.",
                    )
                    .await?
                {
                    return Ok(preview);
                }
                match self.control.patch_config(patch).await {
                    Ok(v) => {
                        self.audit(name, "config_patch", false, true, "ok", "config patched")
                            .await;
                        Ok(v)
                    }
                    Err(e) => {
                        self.audit(name, "config_patch", false, true, "error", &e.to_string())
                            .await;
                        Err(e)
                    }
                }
            }
            "monarr_transfers_list" => {
                let list = self.control.list_transfers().await?;
                let q = opt_str(&args, "q").map(str::to_ascii_lowercase);
                let state_filter = opt_str(&args, "state").map(str::to_ascii_lowercase);
                let category_filter = opt_str(&args, "category").map(str::to_ascii_lowercase);
                let tag_filter = opt_str(&args, "tag").map(str::to_ascii_lowercase);
                let backend_filter = opt_str(&args, "backend").map(str::to_ascii_lowercase);
                let limit = opt_usize(&args, "limit", 50).min(250);
                let offset = opt_usize(&args, "offset", 0);
                let include_files = opt_bool(&args, "include_files", false);

                let filtered: Vec<_> = list
                    .into_iter()
                    .filter(|t| {
                        if let Some(ref needle) = q {
                            let hit = t.name.to_ascii_lowercase().contains(needle)
                                || t.info_hash.to_ascii_lowercase().contains(needle)
                                || t.tracker_domain
                                    .as_deref()
                                    .is_some_and(|d| d.to_ascii_lowercase().contains(needle))
                                || t.category
                                    .as_deref()
                                    .is_some_and(|c| c.to_ascii_lowercase().contains(needle));
                            if !hit {
                                return false;
                            }
                        }
                        if let Some(ref st) = state_filter {
                            let state_s = serde_json::to_value(t.state)
                                .ok()
                                .and_then(|v| v.as_str().map(str::to_ascii_lowercase))
                                .unwrap_or_default();
                            let client_s = t
                                .client_state
                                .as_deref()
                                .map(str::to_ascii_lowercase)
                                .unwrap_or_default();
                            if state_s != *st && client_s != *st {
                                return false;
                            }
                        }
                        if let Some(ref cat) = category_filter {
                            if t.category
                                .as_deref()
                                .map(str::to_ascii_lowercase)
                                .as_deref()
                                != Some(cat.as_str())
                            {
                                return false;
                            }
                        }
                        if let Some(ref tag) = tag_filter {
                            if !t.tags.iter().any(|x| x.eq_ignore_ascii_case(tag)) {
                                return false;
                            }
                        }
                        if let Some(ref be) = backend_filter {
                            let be_s = serde_json::to_value(t.backend)
                                .ok()
                                .and_then(|v| v.as_str().map(str::to_ascii_lowercase))
                                .unwrap_or_default();
                            if be_s != *be {
                                return false;
                            }
                        }
                        true
                    })
                    .collect();

                let total = filtered.len();
                let page: Vec<Value> = filtered
                    .into_iter()
                    .skip(offset)
                    .take(limit)
                    .map(|t| {
                        let files_count = t.files.len();
                        let mut v = serde_json::to_value(t).unwrap_or(Value::Null);
                        if !include_files {
                            if let Some(obj) = v.as_object_mut() {
                                obj.remove("files");
                                obj.insert("files_count".into(), json!(files_count));
                            }
                        }
                        v
                    })
                    .collect();
                let returned = page.len();
                Ok(self
                    .fence_payload_live(json!({
                        "total": total,
                        "count": returned,
                        "limit": limit,
                        "offset": offset,
                        "returned": returned,
                        "include_files": include_files,
                        "transfers": page
                    }))
                    .await)
            }
            "monarr_transfer_add" => {
                self.check_read_only(name, "transfer_add").await?;
                let source = if let Some(b64) = args.get("torrent_base64").and_then(|v| v.as_str())
                {
                    let raw = base64::engine::general_purpose::STANDARD
                        .decode(b64)
                        .map_err(|e| MonarrError::Parse(format!("invalid base64: {e}")))?;
                    TransferSource::TorrentBytes(raw)
                } else if let Some(m) = args.get("magnet").and_then(|v| v.as_str()) {
                    TransferSource::Magnet(m.to_string())
                } else {
                    return Err(MonarrError::Parse(
                        "provide either 'magnet' or 'torrent_base64'".into(),
                    ));
                };
                match self
                    .control
                    .add_transfer(AddTransferRequest {
                        source,
                        save_path: None,
                        category: args
                            .get("category")
                            .and_then(|v| v.as_str())
                            .map(ToOwned::to_owned),
                        tags: vec!["mcp".into()],
                        paused: args
                            .get("paused")
                            .and_then(|v| v.as_bool())
                            .unwrap_or(false),
                        skip_hash_check: false,
                        preferred_backend: None,
                        tracker_hint: args
                            .get("tracker_hint")
                            .and_then(|v| v.as_str())
                            .map(ToOwned::to_owned),
                        auto_tmm: None,
                        content_layout: None,
                        preferred_backend_name: None,
                        initial_file_priorities: None,
                        ratio_limit: None,
                        seeding_time_limit_mins: None,
                    })
                    .await
                {
                    Ok(added) => {
                        self.audit(name, "transfer_add", false, true, "ok", &added.info_hash)
                            .await;
                        Ok(self
                            .fence_payload_live(serde_json::to_value(added).unwrap_or_default())
                            .await)
                    }
                    Err(e) => {
                        self.audit(name, "transfer_add", false, true, "error", &e.to_string())
                            .await;
                        Err(e)
                    }
                }
            }
            "monarr_transfer_control" => {
                let hash = args
                    .get("info_hash")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| MonarrError::Parse("missing 'info_hash'".into()))?;
                let action_s = args
                    .get("action")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| MonarrError::Parse("missing 'action'".into()))?;
                let action = match action_s {
                    "pause" => TransferAction::Pause,
                    "resume" => TransferAction::Resume,
                    "recheck" => TransferAction::Recheck,
                    "remove" => TransferAction::Remove,
                    other => return Err(MonarrError::Parse(format!("unknown action '{other}'"))),
                };
                let policy = match args.get("delete_policy").and_then(|v| v.as_str()) {
                    Some("torrent_only") => DeletePolicy::TorrentOnly,
                    Some("force_delete") => DeletePolicy::ForceDelete,
                    _ => DeletePolicy::SafeHardlink,
                };
                let action_desc = format!("{action_s}:{hash}:{policy:?}");
                self.check_read_only(name, &action_desc).await?;

                if action == TransferAction::Remove {
                    if let Some(mut preview) = self
                        .enforce_confirm_or_preview(
                            name,
                            &action_desc,
                            &args,
                            "Re-invoke with confirm_token to remove this transfer.",
                        )
                        .await?
                    {
                        let target_ctx = self.build_remove_preview_context(hash).await;
                        if let Some(obj) = preview.as_object_mut() {
                            obj.insert("delete_policy".into(), json!(policy));
                            if let Some(ctx) = target_ctx {
                                obj.insert("target".into(), ctx);
                            }
                        }
                        return Ok(preview);
                    }
                }

                match self.control.control_transfer(hash, action, policy).await {
                    Ok(()) => {
                        self.audit(name, &action_desc, false, true, "ok", &action_desc)
                            .await;
                        Ok(
                            json!({ "ok": true, "info_hash": hash, "action": action_s, "delete_policy": policy }),
                        )
                    }
                    Err(e) => {
                        self.audit(name, &action_desc, false, true, "error", &e.to_string())
                            .await;
                        Err(e)
                    }
                }
            }
            "monarr_transfer_inspect" => {
                let hash = args
                    .get("info_hash")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| MonarrError::Parse("missing 'info_hash'".into()))?;
                let files_limit = opt_usize(&args, "files_limit", 50).min(500);
                let files_offset = opt_usize(&args, "files_offset", 0);
                let peers_limit = opt_usize(&args, "peers_limit", 50).min(250);
                let mut detail = self.control.inspect_transfer(hash).await?;
                project_transfer_inspect(&mut detail, files_limit, files_offset, peers_limit);
                Ok(self.fence_payload_live(detail).await)
            }
            "monarr_transfer_bind" => {
                self.check_read_only(name, "transfer_bind").await?;
                let hash = args
                    .get("info_hash")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| MonarrError::Parse("missing 'info_hash'".into()))?;
                let res = self.control.bind_transfer_files(hash, args.clone()).await?;
                self.audit(name, hash, false, true, "ok", "bound transfer file slots")
                    .await;
                Ok(self.fence_payload_live(res).await)
            }
            "monarr_transfer_tune" => {
                self.check_read_only(name, "transfer_tune").await?;
                let hash = args
                    .get("info_hash")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| MonarrError::Parse("missing 'info_hash'".into()))?
                    .to_string();
                let location = args.get("location").and_then(|v| v.as_str());
                let trackers = args.get("trackers").filter(|v| !v.is_null());
                let parsed_file_prio = if let (Some(ids_v), Some(prio)) = (
                    args.get("file_ids"),
                    args.get("priority")
                        .and_then(|v| v.as_u64())
                        .and_then(|n| u8::try_from(n).ok()),
                ) {
                    let file_ids: Vec<usize> = serde_json::from_value(ids_v.clone())
                        .map_err(|e| MonarrError::Parse(format!("invalid file_ids: {e}")))?;
                    Some((file_ids, prio))
                } else {
                    None
                };
                let mut req = args.clone();
                if let Some(obj) = req.as_object_mut() {
                    obj.remove("confirm_token");
                }
                if location.is_some() || trackers.is_some() {
                    let action_desc = format!("transfer_tune:{hash}:{req}");
                    if let Some(preview) = self
                        .enforce_confirm_or_preview(
                            name,
                            &action_desc,
                            &args,
                            "Re-invoke with confirm_token to relocate transfer files or modify tracker URLs.",
                        )
                        .await?
                    {
                        return Ok(preview);
                    }
                }
                let tune_res = self.control.tune_transfer(&hash, req).await?;
                let mut steps = serde_json::Map::new();
                steps.insert("tune".into(), tune_res.clone());
                if let Some(loc) = location {
                    let loc_res = self.control.set_transfer_location(&hash, loc).await?;
                    steps.insert("location".into(), loc_res);
                }
                if let Some((file_ids, prio)) = parsed_file_prio {
                    let prio_res = self
                        .control
                        .set_transfer_file_priority(&hash, file_ids, prio)
                        .await?;
                    steps.insert("file_priority".into(), prio_res);
                }
                if let Some(tr) = trackers {
                    let tr_res = self
                        .control
                        .edit_transfer_trackers(&hash, tr.clone())
                        .await?;
                    steps.insert("trackers".into(), tr_res);
                }
                self.audit(name, "transfer_tune", false, true, "ok", &hash)
                    .await;
                let mut out = match tune_res {
                    Value::Object(map) => map,
                    other => {
                        let mut m = serde_json::Map::new();
                        m.insert("ok".into(), Value::Bool(true));
                        m.insert("info_hash".into(), Value::String(hash));
                        m.insert("tune".into(), other);
                        m
                    }
                };
                out.insert("steps".into(), Value::Object(steps));
                Ok(Value::Object(out))
            }
            "monarr_transfer_limits" => {
                let has_update = args.get("download_limit_bps").is_some()
                    || args.get("upload_limit_bps").is_some()
                    || args.get("alt_speed_enabled").is_some();
                if has_update {
                    self.check_read_only(name, "transfer_limits").await?;
                    let res = self.control.transfer_global_limits(Some(args)).await?;
                    self.audit(name, "transfer_limits", false, true, "ok", "updated")
                        .await;
                    Ok(res)
                } else {
                    self.control.transfer_global_limits(None).await
                }
            }
            "monarr_transfer_route" => {
                let has_update = args.get("tracker").is_some()
                    || args.get("remove_tracker").is_some()
                    || args.get("default_backend").is_some();
                if has_update {
                    self.check_read_only(name, "transfer_route").await?;
                    let res = self.control.update_transfer_route(args).await?;
                    self.audit(name, "transfer_route", false, true, "ok", "updated")
                        .await;
                    Ok(res)
                } else {
                    self.control.transfer_routing_status().await
                }
            }
            "monarr_transfer_migrate" => {
                let dry_run = args
                    .get("dry_run")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(true);
                let remove_source = args
                    .get("remove_source")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let mut req = args.clone();
                if let Some(obj) = req.as_object_mut() {
                    obj.remove("confirm_token");
                }
                let action_desc = format!("transfer_migrate:{req}");
                if !dry_run {
                    self.check_read_only(name, &action_desc).await?;
                    if remove_source {
                        if let Some(preview) = self
                            .enforce_confirm_or_preview(
                                name,
                                &action_desc,
                                &args,
                                "Re-invoke with confirm_token to migrate transfers and remove source entries.",
                            )
                            .await?
                        {
                            return Ok(preview);
                        }
                    }
                }
                let res = self.control.migrate_transfers(req).await;
                self.audit_and_fence(name, &action_desc, dry_run, !dry_run, "completed", res)
                    .await
            }
            "monarr_bt_telemetry" => {
                let mut res = self.control.bt_native_telemetry().await?;
                let hash_filter = opt_str(&args, "hash").map(str::to_ascii_lowercase);
                let state_filter = opt_str(&args, "state").map(str::to_ascii_lowercase);
                let include_torrents = args
                    .get("include_torrents")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(hash_filter.is_some());
                let limit = opt_usize(&args, "limit", 50).min(250);
                let offset = opt_usize(&args, "offset", 0);
                let include_security_events = opt_bool(&args, "include_security_events", false);
                project_bt_telemetry(
                    &mut res,
                    include_torrents,
                    hash_filter.as_deref(),
                    state_filter.as_deref(),
                    limit,
                    offset,
                    include_security_events,
                );
                Ok(self.fence_payload_live(res).await)
            }
            "monarr_bt_telemetry_windows" => {
                let res = self.control.bt_native_telemetry_windows().await?;
                Ok(self.fence_payload_live(res).await)
            }
            "monarr_bt_diagnose" => {
                let res = self.control.bt_native_diagnose().await?;
                Ok(self.fence_payload_live(res).await)
            }
            "monarr_bt_dials_get" => {
                let include_specs = opt_bool(&args, "include_specs", false);
                let mut res = self.control.bt_native_dials_get().await?;
                if let Some(obj) = res.as_object_mut() {
                    let specs_count = obj
                        .get("specs")
                        .and_then(|v| v.as_array())
                        .map_or(0, Vec::len);
                    obj.insert("specs_included".into(), json!(include_specs));
                    obj.insert("specs_count".into(), json!(specs_count));
                    if !include_specs {
                        obj.remove("specs");
                    }
                }
                Ok(res)
            }
            "monarr_bt_dials_tune" => {
                self.check_read_only(name, "bt_dials_tune").await?;
                let res = self.control.bt_native_dials_patch(args.clone()).await?;
                self.audit(
                    name,
                    "bt_dials_tune",
                    false,
                    true,
                    "ok",
                    "dial_patch_applied",
                )
                .await;
                Ok(res)
            }
            "monarr_bt_dials_canary" => {
                let action = args.get("action").and_then(|v| v.as_str()).ok_or_else(|| {
                    MonarrError::Config(
                        "monarr_bt_dials_canary requires 'action' ('commit' or 'rollback')".into(),
                    )
                })?;
                self.check_read_only(name, "bt_dials_canary").await?;
                let res = match action {
                    "commit" => self.control.bt_native_dials_commit().await?,
                    "rollback" => self.control.bt_native_dials_rollback().await?,
                    other => {
                        return Err(MonarrError::Config(format!(
                        "invalid bt_dials_canary action '{other}'; expected 'commit' or 'rollback'"
                    )))
                    }
                };
                self.audit(name, "bt_dials_canary", false, true, "ok", action)
                    .await;
                Ok(res)
            }
            "monarr_bt_rl_control" => {
                let action = args
                    .get("action")
                    .and_then(|v| v.as_str())
                    .unwrap_or("status");
                if action != "status" {
                    self.check_read_only(name, "bt_rl_control").await?;
                }
                let res = self.control.bt_native_rl_control(args.clone()).await?;
                if action != "status" {
                    self.audit(name, "bt_rl_control", false, true, "ok", action)
                        .await;
                }
                Ok(res)
            }
            "monarr_bt_strict_mode" => {
                let enabled = args
                    .get("enabled")
                    .and_then(|v| v.as_bool())
                    .ok_or_else(|| {
                        MonarrError::Config(
                            "monarr_bt_strict_mode requires boolean 'enabled'".into(),
                        )
                    })?;
                let action_desc = format!("bt_strict_mode:enabled={enabled}");
                self.check_read_only(name, &action_desc).await?;
                if !enabled {
                    if let Some(preview) = self
                        .enforce_confirm_or_preview(
                            name,
                            &action_desc,
                            &args,
                            "Re-invoke with confirm_token to disable global strict private-tracker mode.",
                        )
                        .await?
                    {
                        return Ok(preview);
                    }
                }
                let res = self.control.bt_native_set_strict_mode(enabled).await?;
                self.audit(
                    name,
                    "bt_strict_mode",
                    false,
                    true,
                    "ok",
                    if enabled {
                        "strict_enabled"
                    } else {
                        "strict_disabled"
                    },
                )
                .await;
                Ok(self.fence_payload_live(res).await)
            }
            "monarr_transfer_reannounce" => {
                let hash = req_str(&args, "info_hash")?;
                let action_desc = format!("reannounce:{hash}");
                self.check_read_only(name, &action_desc).await?;
                match self.control.bt_reannounce(hash).await {
                    Ok(res) => {
                        self.audit(name, &action_desc, false, true, "ok", hash)
                            .await;
                        Ok(res)
                    }
                    Err(e) => {
                        self.audit(name, &action_desc, false, true, "error", &e.to_string())
                            .await;
                        Err(e)
                    }
                }
            }
            "monarr_transfer_pieces" => {
                let hash = req_str(&args, "info_hash")?;
                let raw = self.control.bt_piece_states(hash).await?;
                let pieces: Vec<u8> = raw
                    .get("pieces")
                    .and_then(|v| v.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|x| x.as_u64().and_then(|n| u8::try_from(n).ok()))
                            .collect()
                    })
                    .unwrap_or_default();
                Ok(rle_encode_piece_states(hash, &pieces))
            }
            "monarr_bt_peers_ban" => {
                let peers: Vec<String> = args
                    .get("peers")
                    .and_then(|v| serde_json::from_value(v.clone()).ok())
                    .unwrap_or_default();
                let cleaned: Vec<String> = peers
                    .into_iter()
                    .map(|p| p.trim().to_string())
                    .filter(|p| !p.is_empty())
                    .collect();
                if cleaned.is_empty() {
                    return Err(MonarrError::Parse(
                        "monarr_bt_peers_ban requires non-empty 'peers' string array".into(),
                    ));
                }
                let action_desc = format!("bt_peers_ban:{}", cleaned.join(","));
                self.check_read_only(name, &action_desc).await?;
                if let Some(mut preview) = self
                    .enforce_confirm_or_preview(
                        name,
                        &action_desc,
                        &args,
                        "Re-invoke with confirm_token to ban the specified peer IPs/endpoints.",
                    )
                    .await?
                {
                    if let Some(obj) = preview.as_object_mut() {
                        obj.insert("peers".into(), json!(cleaned));
                        obj.insert("peer_count".into(), json!(cleaned.len()));
                    }
                    return Ok(preview);
                }
                match self.control.ban_transfer_peers(cleaned.clone()).await {
                    Ok(res) => {
                        self.audit(
                            name,
                            &action_desc,
                            false,
                            true,
                            "ok",
                            &format!("banned {} peer(s)", cleaned.len()),
                        )
                        .await;
                        Ok(res)
                    }
                    Err(e) => {
                        self.audit(name, &action_desc, false, true, "error", &e.to_string())
                            .await;
                        Err(e)
                    }
                }
            }
            "monarr_bt_banned_ips" => {
                let res = self.control.bt_banned_ips().await?;
                Ok(self.fence_payload_live(res).await)
            }
            "monarr_transfer_queue_priority" => {
                let hash = req_str(&args, "info_hash")?;
                let action = req_str(&args, "action")?;
                let normalized = match action.trim().to_ascii_lowercase().as_str() {
                    "top" => "top",
                    "bottom" => "bottom",
                    "up" | "increase" => "up",
                    "down" | "decrease" => "down",
                    other => {
                        return Err(MonarrError::Parse(format!(
                            "invalid queue priority action '{other}'; expected 'top', 'bottom', 'up', or 'down'"
                        )));
                    }
                };
                let action_desc = format!("queue_priority:{hash}:{normalized}");
                self.check_read_only(name, &action_desc).await?;
                match self.control.bt_set_queue_priority(hash, normalized).await {
                    Ok(res) => {
                        self.audit(name, &action_desc, false, true, "ok", normalized)
                            .await;
                        Ok(res)
                    }
                    Err(e) => {
                        self.audit(name, &action_desc, false, true, "error", &e.to_string())
                            .await;
                        Err(e)
                    }
                }
            }
            "monarr_diagnose_transfer" => {
                let query_orig = args
                    .get("query")
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| MonarrError::Parse("missing 'query' string".into()))?;
                let q = query_orig.to_ascii_lowercase();
                let transfers = self.control.list_transfers().await?;
                let audit_val: Option<Value> = None;
                let audit_entries = audit_val
                    .as_ref()
                    .and_then(|v| v.get("entries"))
                    .and_then(|v| v.as_array());

                let matched: Vec<_> = transfers
                    .into_iter()
                    .filter(|t| {
                        t.info_hash.to_ascii_lowercase() == q
                            || t.info_hash.to_ascii_lowercase().contains(&q)
                            || t.name.to_ascii_lowercase().contains(&q)
                    })
                    .take(10)
                    .collect();

                let mut diagnostics: Vec<Value> = Vec::with_capacity(matched.len());
                for t in matched {
                    let entry = audit_entries.and_then(|entries| {
                        entries.iter().find(|e| {
                            e.get("info_hash")
                                .and_then(|h| h.as_str())
                                .map(|h| h.eq_ignore_ascii_case(&t.info_hash))
                                .unwrap_or(false)
                        })
                    });
                    let bt_diag = self
                        .control
                        .bt_native_diagnose_torrent(&t.info_hash)
                        .await
                        .ok();
                    let mut findings = Vec::new();
                    if t.state == TransferState::Error {
                        findings.push("Transfer is in Error state".to_string());
                    } else if t.state == TransferState::Paused {
                        findings.push("Transfer is Paused".to_string());
                    }
                    if let Some(ref st) = t.tracker_status {
                        if !st.trim().is_empty() {
                            findings.push(format!("Tracker status: {st}"));
                        }
                    }
                    if let Some(ref bd) = bt_diag {
                        if let Some(cause) = bd.get("cause").and_then(|v| v.as_str()) {
                            if cause != "healthy" {
                                let summary =
                                    bd.get("summary").and_then(|v| v.as_str()).unwrap_or(cause);
                                findings.push(format!("BT diagnosis ({cause}): {summary}"));
                            }
                        }
                    }
                    if let Some(e) = entry {
                        if let Some(cls) = e.get("classification").and_then(|v| v.as_str()) {
                            findings.push(format!("Guardian classification: {cls}"));
                        }
                        if let Some(missing) = e.get("missing_files").and_then(|v| v.as_u64()) {
                            if missing > 0 {
                                findings.push(format!("{missing} file(s) missing on disk"));
                            }
                        }
                        if let Some(links) = e.get("shared_hardlinks").and_then(|v| v.as_u64()) {
                            if links > 0 {
                                findings.push(format!(
                                    "{links} file(s) share hardlinks with media library or cross-seeds"
                                ));
                            }
                        }
                    }
                    if findings.is_empty() {
                        findings.push("Healthy: no issues detected".to_string());
                    }
                    diagnostics.push(json!({
                        "transfer": t,
                        "guardian_entry": entry,
                        "bt_diagnosis": bt_diag,
                        "findings": findings,
                    }));
                }

                Ok(self
                    .fence_payload_live(json!({
                        "query": query_orig,
                        "matched_count": diagnostics.len(),
                        "diagnostics": diagnostics,
                    }))
                    .await)
            }
            "monarr_queue_hygiene" => {
                let dry = args
                    .get("dry_run")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(true);
                let action_desc = format!("queue_hygiene:dry_run={dry}");
                if !dry {
                    if let Some(preview) = self
                        .guard_live_mutation(
                            name,
                            &action_desc,
                            &args,
                            "Re-invoke with confirm_token to execute live queue hygiene actions.",
                        )
                        .await?
                    {
                        return Ok(preview);
                    }
                }
                let res = self.control.evaluate_queue_hygiene(dry).await;
                self.audit_and_fence(name, &action_desc, dry, !dry, "queue_hygiene", res)
                    .await
            }
            "monarr_transfer_blocklist" => {
                let hash = args
                    .get("info_hash")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| MonarrError::Parse("missing 'info_hash'".into()))?;
                let reason = args
                    .get("reason")
                    .and_then(|v| v.as_str())
                    .unwrap_or("mcp blocklisted");
                let action_desc = format!("transfer_blocklist:{hash}:{reason}");
                if let Some(preview) = self
                    .guard_live_mutation(
                        name,
                        &action_desc,
                        &args,
                        "Re-invoke with confirm_token to blocklist and remove this transfer.",
                    )
                    .await?
                {
                    return Ok(preview);
                }
                let res = self.control.blocklist_transfer(hash, reason).await;
                self.audit_and_fence(name, &action_desc, false, true, hash, res)
                    .await
            }
            "monarr_queue_list" => {
                let res = self.control.activity_queue().await?;
                Ok(self.fence_payload_live(res).await)
            }
            "monarr_blocklist_list" => {
                let item_id = args.get("item_id").and_then(|v| v.as_str());
                let res = self.control.blocklist_list(item_id).await?;
                Ok(self.fence_payload_live(res).await)
            }
            "monarr_bt_categories_tags" => {
                let categories = self.control.bt_list_categories().await?;
                let tags = self.control.bt_list_tags().await?;
                Ok(self
                    .fence_payload_live(json!({
                        "categories": categories,
                        "tags": tags,
                    }))
                    .await)
            }
            other => Err(MonarrError::NotFound(format!("unknown MCP tool '{other}'"))),
        }
    }
    async fn build_remove_preview_context(&self, hash: &str) -> Option<Value> {
        let mut ctx = serde_json::Map::new();
        ctx.insert("info_hash".into(), Value::String(hash.to_string()));

        if let Ok(detail) = self.control.inspect_transfer(hash).await {
            let info = detail.get("info").unwrap_or(&detail);
            if let Some(v) = info.get("name") {
                ctx.insert("name".into(), v.clone());
            }
            if let Some(v) = info
                .get("total_bytes")
                .or_else(|| info.get("size_bytes"))
                .or_else(|| info.get("size"))
            {
                ctx.insert("size_bytes".into(), v.clone());
            }
            if let Some(v) = info.get("backend") {
                ctx.insert("backend".into(), v.clone());
            }
            if let Some(v) = info.get("state") {
                ctx.insert("state".into(), v.clone());
            }
            if let Some(v) = info.get("is_private") {
                ctx.insert("is_private".into(), v.clone());
            }
            if let Some(v) = info.get("tracker_domain") {
                ctx.insert("tracker_domain".into(), v.clone());
            }
            if let Some(v) = info.get("ratio") {
                ctx.insert("ratio".into(), v.clone());
            }
            if let Some(v) = info.get("seed_time_secs") {
                ctx.insert("seed_time_secs".into(), v.clone());
            }
            for extra_key in [
                "shared_hardlinks",
                "hardlinks",
                "hnr_status",
                "classification",
                "provenance",
            ] {
                if let Some(v) = detail.get(extra_key).or_else(|| info.get(extra_key)) {
                    ctx.insert(extra_key.into(), v.clone());
                }
            }
        } else if let Ok(transfers) = self.control.list_transfers().await {
            if let Some(t) = transfers
                .into_iter()
                .find(|t| t.info_hash.eq_ignore_ascii_case(hash))
            {
                ctx.insert("name".into(), Value::String(t.name));
                ctx.insert("size_bytes".into(), json!(t.total_bytes));
                ctx.insert("backend".into(), json!(t.backend));
                ctx.insert("state".into(), json!(t.state));
                ctx.insert("is_private".into(), json!(t.is_private));
                if let Some(dom) = t.tracker_domain {
                    ctx.insert("tracker_domain".into(), Value::String(dom));
                }
                ctx.insert("ratio".into(), json!(t.ratio));
                ctx.insert("seed_time_secs".into(), json!(t.seed_time_secs));
            }
        }

        if ctx.len() <= 1 {
            return None;
        }
        Some(self.fence_payload_live(Value::Object(ctx)).await)
    }

    async fn guard_live_mutation(
        &self,
        tool: &str,
        action_desc: &str,
        args: &Value,
        confirm_msg: &str,
    ) -> Result<Option<Value>> {
        self.check_read_only(tool, action_desc).await?;
        self.enforce_confirm_or_preview(tool, action_desc, args, confirm_msg)
            .await
    }

    async fn audit_and_fence(
        &self,
        tool: &str,
        action_desc: &str,
        dry_run: bool,
        confirmed: bool,
        detail: &str,
        res: Result<Value>,
    ) -> Result<Value> {
        match res {
            Ok(val) => {
                self.audit(tool, action_desc, dry_run, confirmed, "ok", detail)
                    .await;
                Ok(self.fence_payload_live(val).await)
            }
            Err(e) => {
                let safe_err = monarr_bt_core::secret::redact_audit_detail(&e.to_string());
                self.audit(tool, action_desc, dry_run, confirmed, "error", &safe_err)
                    .await;
                Err(e)
            }
        }
    }
}

fn opt_str<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key)
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn req_str<'a>(args: &'a Value, key: &str) -> Result<&'a str> {
    opt_str(args, key).ok_or_else(|| MonarrError::Parse(format!("missing '{key}'")))
}

fn opt_bool(args: &Value, key: &str, default: bool) -> bool {
    args.get(key).and_then(|v| v.as_bool()).unwrap_or(default)
}

fn opt_usize(args: &Value, key: &str, default: usize) -> usize {
    args.get(key)
        .and_then(|v| v.as_u64())
        .and_then(|n| usize::try_from(n).ok())
        .unwrap_or(default)
}

fn project_bt_telemetry(
    val: &mut Value,
    include_torrents: bool,
    hash_filter: Option<&str>,
    state_filter: Option<&str>,
    limit: usize,
    offset: usize,
    include_security_events: bool,
) {
    let Some(obj) = val.as_object_mut() else {
        return;
    };

    if let Some(Value::Array(torrents)) = obj.remove("torrents") {
        let raw_total = torrents.len();
        if include_torrents {
            let filtered: Vec<Value> = torrents
                .into_iter()
                .filter(|t| {
                    if let Some(h) = hash_filter {
                        let matched = t
                            .get("info_hash")
                            .and_then(|v| v.as_str())
                            .is_some_and(|s| s.to_ascii_lowercase().contains(h));
                        if !matched {
                            return false;
                        }
                    }
                    if let Some(st) = state_filter {
                        let matched = t
                            .get("state")
                            .and_then(|v| v.as_str())
                            .is_some_and(|s| s.eq_ignore_ascii_case(st));
                        if !matched {
                            return false;
                        }
                    }
                    true
                })
                .collect();
            let filtered_total = filtered.len();
            let page: Vec<Value> = filtered.into_iter().skip(offset).take(limit).collect();
            let returned = page.len();
            obj.insert("torrents_total".into(), json!(filtered_total));
            obj.insert("torrents_unfiltered_total".into(), json!(raw_total));
            obj.insert("torrents_returned".into(), json!(returned));
            obj.insert("torrents_included".into(), json!(true));
            obj.insert("limit".into(), json!(limit));
            obj.insert("offset".into(), json!(offset));
            obj.insert("torrents".into(), Value::Array(page));
        } else {
            obj.insert("torrents_total".into(), json!(raw_total));
            obj.insert("torrents_returned".into(), json!(0));
            obj.insert("torrents_included".into(), json!(false));
        }
    } else {
        obj.insert("torrents_included".into(), json!(include_torrents));
    }

    if let Some(Value::Array(events)) = obj.remove("recent_security_events") {
        let total = events.len();
        obj.insert("security_events_total".into(), json!(total));
        obj.insert(
            "security_events_included".into(),
            json!(include_security_events),
        );
        if include_security_events {
            let cap = limit.clamp(1, 200);
            let capped: Vec<Value> = events.into_iter().take(cap).collect();
            obj.insert("security_events_returned".into(), json!(capped.len()));
            obj.insert("recent_security_events".into(), Value::Array(capped));
        } else {
            obj.insert("security_events_returned".into(), json!(0));
        }
    }
}

fn project_transfer_inspect(
    val: &mut Value,
    files_limit: usize,
    files_offset: usize,
    peers_limit: usize,
) {
    let Some(obj) = val.as_object_mut() else {
        return;
    };

    let mut files_total = 0usize;
    let mut files_returned = 0usize;
    if let Some(Value::Array(files)) = obj.get_mut("files") {
        files_total = files.len();
        let sliced: Vec<Value> = files
            .iter()
            .skip(files_offset)
            .take(files_limit)
            .cloned()
            .collect();
        files_returned = sliced.len();
        *files = sliced;
    }
    if let Some(info_obj) = obj.get_mut("info").and_then(Value::as_object_mut) {
        if let Some(Value::Array(info_files)) = info_obj.get_mut("files") {
            let info_total = info_files.len();
            if files_total == 0 {
                files_total = info_total;
            }
            let sliced: Vec<Value> = info_files
                .iter()
                .skip(files_offset)
                .take(files_limit)
                .cloned()
                .collect();
            if files_returned == 0 {
                files_returned = sliced.len();
            }
            *info_files = sliced;
        }
    }
    obj.insert("files_total".into(), json!(files_total));
    obj.insert("files_offset".into(), json!(files_offset));
    obj.insert("files_limit".into(), json!(files_limit));
    obj.insert("files_returned".into(), json!(files_returned));

    let mut peers_total = 0usize;
    let mut peers_returned = 0usize;
    if let Some(Value::Array(peers)) = obj.get_mut("peers") {
        peers_total = peers.len();
        peers.truncate(peers_limit);
        peers_returned = peers.len();
    }
    obj.insert("peers_total".into(), json!(peers_total));
    obj.insert("peers_limit".into(), json!(peers_limit));
    obj.insert("peers_returned".into(), json!(peers_returned));
}

fn rle_encode_piece_states(info_hash: &str, pieces: &[u8]) -> Value {
    const MAX_RLE_RUNS: usize = 512;
    let mut have = 0usize;
    let mut downloading = 0usize;
    let mut missing = 0usize;
    let mut runs: Vec<[u64; 2]> = Vec::new();
    let mut runs_truncated = false;

    for &state in pieces {
        match state {
            2 => have += 1,
            1 => downloading += 1,
            _ => missing += 1,
        }
        let code = u64::from(state.min(2));
        if let Some(last) = runs.last_mut() {
            if last[0] == code {
                last[1] += 1;
                continue;
            }
        }
        if runs.len() < MAX_RLE_RUNS {
            runs.push([code, 1]);
        } else {
            runs_truncated = true;
        }
    }

    let total = pieces.len();
    let completion_pct = if total == 0 {
        0.0
    } else {
        ((have as f64 / total as f64) * 10_000.0).round() / 100.0
    };

    json!({
        "info_hash": info_hash,
        "total": total,
        "have": have,
        "downloading": downloading,
        "missing": missing,
        "completion_pct": completion_pct,
        "encoding": "rle",
        "state_legend": { "0": "missing", "1": "downloading", "2": "have" },
        "runs_count": runs.len(),
        "runs_truncated": runs_truncated,
        "runs": runs,
    })
}

#[cfg(test)]
mod tests {
    use crate::tools::all_tool_definitions;
    use std::collections::BTreeSet;

    #[test]
    fn mcp_tool_definitions_and_dispatch_have_exact_1_to_1_parity() {
        let defs = all_tool_definitions();
        let arr = defs.as_array().expect("tool definitions array");
        let defined: BTreeSet<String> = arr
            .iter()
            .map(|t| t["name"].as_str().expect("tool name").to_string())
            .collect();
        assert_eq!(
            defined.len(),
            33,
            "expected 33 standalone BT/core/transfer MCP tools"
        );
        let src = include_str!("dispatch.rs");
        let dispatch_fn = src
            .split("async fn dispatch_tool(")
            .nth(1)
            .expect("dispatch_tool body")
            .split("unknown MCP tool")
            .next()
            .expect("match body");
        let mut dispatched = BTreeSet::new();
        for line in dispatch_fn.lines() {
            let trimmed = line.trim();
            if let Some(rest) = trimmed.strip_prefix('"') {
                if let Some((name, after)) = rest.split_once('"') {
                    if name.starts_with("monarr_") && after.trim_start().starts_with("=>") {
                        dispatched.insert(name.to_string());
                    }
                }
            }
        }
        assert_eq!(
            defined, dispatched,
            "tools.rs and dispatch.rs must match 1-to-1"
        );
    }
}
