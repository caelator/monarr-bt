use serde_json::{json, Value};

pub fn toolset_for_tool(name: &str) -> &'static str {
    if name.starts_with("monarr_bt_")
        || matches!(
            name,
            "monarr_transfer_inspect"
                | "monarr_transfer_tune"
                | "monarr_transfer_limits"
                | "monarr_transfer_route"
                | "monarr_transfer_migrate"
                | "monarr_transfer_bind"
                | "monarr_transfer_reannounce"
                | "monarr_transfer_pieces"
                | "monarr_transfer_queue_priority"
        )
    {
        return "bt";
    }
    if matches!(
        name,
        "monarr_transfers_list"
            | "monarr_transfer_add"
            | "monarr_transfer_control"
            | "monarr_transfer_blocklist"
            | "monarr_diagnose_transfer"
            | "monarr_queue_hygiene"
            | "monarr_queue_list"
            | "monarr_blocklist_list"
    ) {
        return "transfers";
    }
    if name.starts_with("monarr_guardian_")
        || name.starts_with("monarr_secret")
        || name.starts_with("monarr_crossseed_")
        || name.starts_with("monarr_cleanuperr_")
        || matches!(
            name,
            "monarr_btn_intel" | "monarr_retention_evaluate" | "monarr_racer_status"
        )
    {
        return "guardian";
    }
    if name.starts_with("monarr_horizon_") {
        return "horizon";
    }
    if name.starts_with("monarr_email_") {
        return "email";
    }
    if name.starts_with("monarr_youtube_") {
        return "youtube";
    }
    if name.starts_with("monarr_livetv_") {
        return "livetv";
    }
    if matches!(
        name,
        "monarr_status"
            | "monarr_modules_list"
            | "monarr_module_toggle"
            | "monarr_config_get"
            | "monarr_config_patch"
            | "monarr_arr_discover"
            | "monarr_arr_port"
            | "monarr_transition_status"
            | "monarr_transition_discover"
            | "monarr_transition_parity"
            | "monarr_transition_shadow"
            | "monarr_transition_cutover"
            | "monarr_transition_rollback"
    ) {
        return "core";
    }
    if name.starts_with("monarr_library_")
        || name.starts_with("monarr_mediaserver_")
        || name.starts_with("monarr_plex_")
        || name.starts_with("monarr_metadata_")
        || name.starts_with("monarr_artwork_")
        || name.starts_with("monarr_tv_")
        || name.starts_with("monarr_indexer")
        || name.starts_with("monarr_subtitles_")
        || name.starts_with("monarr_postprocess_")
        || matches!(
            name,
            "monarr_search"
                | "monarr_scoring_explain"
                | "monarr_movie_detail"
                | "monarr_interactive_search"
                | "monarr_wanted_list"
                | "monarr_rename_preview"
                | "monarr_profiles_list"
                | "monarr_node_priority"
                | "monarr_delete_preview"
                | "monarr_delete_catalog_item"
                | "monarr_import_lists"
        )
    {
        return "media";
    }
    "ecosystem"
}

fn annotations_for_tool(name: &str) -> Value {
    let read_only = matches!(
        name,
        "monarr_status"
            | "monarr_modules_list"
            | "monarr_config_get"
            | "monarr_indexer_list"
            | "monarr_indexer_test"
            | "monarr_indexer_telemetry"
            | "monarr_search"
            | "monarr_transfers_list"
            | "monarr_library_list"
            | "monarr_library_wall"
            | "monarr_delete_preview"
            | "monarr_import_lists"
            | "monarr_scoring_explain"
            | "monarr_guardian_audit"
            | "monarr_guardian_rules"
            | "monarr_guardian_orphans"
            | "monarr_cleanuperr_history"
            | "monarr_diagnose_transfer"
            | "monarr_mediaserver_status"
            | "monarr_plex_status"
            | "monarr_plex_sessions"
            | "monarr_plex_drift"
            | "monarr_secrets_status"
            | "monarr_secret_request"
            | "monarr_btn_intel"
            | "monarr_crossseed_btn_hashes"
            | "monarr_crossseed_status"
            | "monarr_arr_discover"
            | "monarr_transition_status"
            | "monarr_transition_discover"
            | "monarr_transition_parity"
            | "monarr_indexers_sync"
            | "monarr_library_discover"
            | "monarr_metadata_status"
            | "monarr_metadata_lookup"
            | "monarr_artwork_candidates"
            | "monarr_transfer_inspect"
            | "monarr_transfer_pieces"
            | "monarr_bt_telemetry"
            | "monarr_bt_telemetry_windows"
            | "monarr_bt_diagnose"
            | "monarr_bt_dials_get"
            | "monarr_bt_banned_ips"
            | "monarr_bt_categories_tags"
            | "monarr_ecosystem_overview"
            | "monarr_item_provenance"
            | "monarr_integrity_scan"
            | "monarr_collections_list"
            | "monarr_collections_rules"
            | "monarr_collections_overlay_status"
            | "monarr_policy_bundles"
            | "monarr_requests_list"
            | "monarr_issues_list"
            | "monarr_telemetry_summary"
            | "monarr_invites_list"
            | "monarr_livetv_channels"
            | "monarr_livetv_status"
            | "monarr_livetv_sources"
            | "monarr_livetv_sessions"
            | "monarr_livetv_epg_now"
            | "monarr_livetv_clients"
            | "monarr_tv_series_detail"
            | "monarr_movie_detail"
            | "monarr_interactive_search"
            | "monarr_wanted_list"
            | "monarr_queue_list"
            | "monarr_blocklist_list"
            | "monarr_rename_preview"
            | "monarr_profiles_list"
            | "monarr_subtitles_profiles"
            | "monarr_postprocess_jobs"
            | "monarr_horizon_status"
            | "monarr_horizon_recent"
            | "monarr_horizon_premieres"
            | "monarr_horizon_next"
            | "monarr_horizon_conflicts"
            | "monarr_email_status"
            | "monarr_racer_status"
            | "monarr_tv_release_metrics"
            | "monarr_email_test"
            | "monarr_youtube_status"
            | "monarr_youtube_channels"
            | "monarr_youtube_videos"
    );
    let destructive = matches!(
        name,
        "monarr_config_patch"
            | "monarr_transfer_control"
            | "monarr_guardian_prune"
            | "monarr_retention_evaluate"
            | "monarr_transfer_blocklist"
            | "monarr_bt_peers_ban"
            | "monarr_delete_catalog_item"
            | "monarr_cleanuperr_execute"
            | "monarr_collections_overlay_reset"
            | "monarr_livetv_session_control"
            | "monarr_livetv_client_revoke"
    );
    let idempotent = read_only
        || matches!(
            name,
            "monarr_module_toggle"
                | "monarr_transfer_limits"
                | "monarr_transfer_route"
                | "monarr_transfer_bind"
                | "monarr_node_priority"
                | "monarr_bt_dials_tune"
                | "monarr_bt_rl_control"
                | "monarr_bt_strict_mode"
                | "monarr_bt_peers_ban"
                | "monarr_transfer_reannounce"
                | "monarr_artwork_pin"
                | "monarr_tv_monitor"
                | "monarr_email_configure"
                | "monarr_youtube_channel_select"
                | "monarr_import_recyclarr_yaml"
                | "monarr_guardian_run_automation"
                | "monarr_subtitles_sync"
                | "monarr_issue_resolve"
                | "monarr_collections_sync"
                | "monarr_collections_overlay_apply"
                | "monarr_collections_overlay_reset"
                | "monarr_livetv_channel_streams_set"
                | "monarr_livetv_client_revoke"
        );
    let open_world = matches!(
        name,
        "monarr_indexer_test"
            | "monarr_search"
            | "monarr_transfer_add"
            | "monarr_transfer_reannounce"
            | "monarr_btn_intel"
            | "monarr_crossseed_btn_hashes"
            | "monarr_crossseed_search"
            | "monarr_metadata_lookup"
            | "monarr_metadata_refresh"
            | "monarr_artwork_candidates"
            | "monarr_interactive_search"
            | "monarr_subtitles_search"
            | "monarr_request_approve_rich"
            | "monarr_collections_sync"
            | "monarr_collections_overlay_apply"
            | "monarr_collections_overlay_reset"
            | "monarr_horizon_sync"
            | "monarr_horizon_curate"
            | "monarr_email_provision_muddlemail"
            | "monarr_email_test"
            | "monarr_email_send"
            | "monarr_youtube_sync_subscriptions"
            | "monarr_youtube_channel_add"
            | "monarr_youtube_poll"
            | "monarr_youtube_grab"
            | "monarr_livetv_source_sync"
    );
    json!({
        "readOnlyHint": read_only,
        "destructiveHint": destructive,
        "idempotentHint": idempotent,
        "openWorldHint": open_world
    })
}

fn attach_tool_annotations(tools: &mut [Value]) {
    for tool in tools {
        if let Some(obj) = tool.as_object_mut() {
            let name = obj
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            obj.insert("annotations".into(), annotations_for_tool(&name));
        }
    }
}

pub fn is_tool_allowed_for_sets(name: &str, toolsets: &[String]) -> bool {
    let wanted: Vec<String> = toolsets
        .iter()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect();
    if wanted.is_empty() {
        return true;
    }
    let set = toolset_for_tool(name);
    wanted.iter().any(|w| w == set)
}

/// Returns `true` when `name` is destructive in its default/unconditional invocation mode
/// (used to exclude unconditionally-destructive tools from `tools/list` when `allow_destructive == false`).
pub fn is_unconditionally_destructive_tool(name: &str) -> bool {
    matches!(
        name,
        "monarr_config_patch"
            | "monarr_module_toggle"
            | "monarr_transfer_blocklist"
            | "monarr_bt_peers_ban"
            | "monarr_bt_strict_mode"
            | "monarr_bt_dials_tune"
            | "monarr_bt_dials_canary"
            | "monarr_delete_catalog_item"
            | "monarr_transfer_tune"
            | "monarr_transfer_queue_priority"
            | "monarr_transfer_bind"
            | "monarr_collections_overlay_reset"
            | "monarr_livetv_session_control"
            | "monarr_livetv_client_revoke"
            | "monarr_livetv_channel_streams_set"
            | "monarr_livetv_rules_apply"
            | "monarr_livetv_epg_automatch"
            | "monarr_email_configure"
            | "monarr_email_provision_muddlemail"
            | "monarr_secret_extract_passkey"
            | "monarr_subtitles_sync"
            | "monarr_horizon_resolve"
            | "monarr_node_priority"
    )
}

/// Returns `true` when invoking `name` with `args` performs a destructive, deleting,
/// configuration-mutating, or high-impact control-plane state change.
pub fn is_destructive_tool(name: &str, args: &Value) -> bool {
    match name {
        "monarr_delete_catalog_item" => {
            // Live deletion unless explicitly called with dry_run=true.
            args.get("dry_run").and_then(Value::as_bool) != Some(true)
        }
        _ if is_unconditionally_destructive_tool(name) => true,
        "monarr_transfer_control" => args
            .get("action")
            .and_then(Value::as_str)
            .map(str::trim)
            .is_some_and(|a| a.eq_ignore_ascii_case("remove") || a.eq_ignore_ascii_case("delete")),
        "monarr_bt_rl_control" => args
            .get("action")
            .and_then(Value::as_str)
            .map(str::trim)
            .is_some_and(|a| a != "status"),
        "monarr_transfer_limits" => {
            args.get("download_limit_bps").is_some()
                || args.get("upload_limit_bps").is_some()
                || args.get("alt_speed_enabled").is_some()
        }
        "monarr_transfer_route" => {
            args.get("tracker").is_some()
                || args.get("remove_tracker").is_some()
                || args.get("default_backend").is_some()
        }
        "monarr_guardian_prune"
        | "monarr_retention_evaluate"
        | "monarr_cleanuperr_execute"
        | "monarr_queue_hygiene"
        | "monarr_transfer_migrate"
        | "monarr_import_recyclarr_yaml"
        | "monarr_policy_sync"
        | "monarr_crossseed_plan_season_pack"
        | "monarr_guardian_run_automation"
        | "monarr_collections_sync"
        | "monarr_collections_overlay_apply"
        | "monarr_transition_shadow"
        | "monarr_transition_cutover"
        | "monarr_transition_rollback" => {
            args.get("dry_run").and_then(Value::as_bool) == Some(false)
        }
        _ => false,
    }
}

pub fn tool_definitions_for_sets(toolsets: &[String]) -> Value {
    let mut all = match all_tool_definitions() {
        Value::Array(arr) => arr,
        _ => Vec::new(),
    };
    all.retain(|t| {
        t.get("name")
            .and_then(|v| v.as_str())
            .is_some_and(|n| is_tool_allowed_for_sets(n, toolsets))
    });
    attach_tool_annotations(&mut all);
    Value::Array(all)
}

pub fn all_tool_definitions() -> Value {
    Value::Array(vec![
        json!({
            "name": "monarr_status",
            "description": "Get overall Monarr health, version, active modules, and runtime summary.",
            "inputSchema": { "type": "object", "properties": {} }
        }),
        json!({
            "name": "monarr_modules_list",
            "description": "List every Monarr capability module with compiled status, runtime enabled flag, and live state.",
            "inputSchema": { "type": "object", "properties": {} }
        }),
        json!({
            "name": "monarr_module_toggle",
            "description": "Enable or disable a compiled Monarr module at runtime without restarting other modules.",
            "inputSchema": {
                "type": "object",
                "required": ["module", "enabled"],
                "properties": {
                    "module": { "type": "string", "description": "Module slug (e.g. indexers, bt-native, media-tv, crossseed, guardian, mediaserver)" },
                    "enabled": { "type": "boolean" }
                }
            }
        }),
        json!({
            "name": "monarr_config_get",
            "description": "Read the active Monarr configuration as JSON with all secrets/passkeys/API keys redacted.",
            "inputSchema": { "type": "object", "properties": {} }
        }),
        json!({
            "name": "monarr_config_patch",
            "description": "Apply a JSON merge-patch to Monarr runtime configuration (preserves redacted secrets automatically). Requires confirm_token when explicit confirmation is enabled.",
            "inputSchema": {
                "type": "object",
                "required": ["patch"],
                "properties": {
                    "patch": { "type": "object" },
                    "confirm_token": { "type": "string", "description": "Two-phase confirmation token returned by a dry-run preview call" }
                }
            }
        }),
        json!({
            "name": "monarr_transfers_list",
            "description": "List active transfers unified across native BitTorrent, qBittorrent, Transmission, and Usenet with pagination, filtering, and compact projection.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "q": { "type": "string", "description": "Case-insensitive substring filter on name, info_hash, tracker_domain, or category" },
                    "state": { "type": "string", "description": "Filter by transfer state (e.g. downloading, seeding, paused, queued, checking, fetching_metadata, error) or client_state" },
                    "category": { "type": "string", "description": "Case-insensitive exact category filter" },
                    "tag": { "type": "string", "description": "Case-insensitive tag membership filter" },
                    "backend": { "type": "string", "enum": ["native_bt", "qbittorrent", "transmission", "usenet"] },
                    "limit": { "type": "integer", "minimum": 0, "maximum": 250, "default": 50 },
                    "offset": { "type": "integer", "minimum": 0, "default": 0 },
                    "include_files": { "type": "boolean", "default": false, "description": "Include per-transfer files[] array (default false for compact responses)" }
                }
            }
        }),
        json!({
            "name": "monarr_transfer_add",
            "description": "Add a magnet link or base64-encoded .torrent to the TransferRouter (routed per tracker policy).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "magnet": { "type": "string" },
                    "torrent_base64": { "type": "string" },
                    "category": { "type": "string" },
                    "paused": { "type": "boolean" },
                    "tracker_hint": { "type": "string" }
                }
            }
        }),
        json!({
            "name": "monarr_transfer_control",
            "description": "Control a transfer (pause, resume, recheck, remove). Remove honors DeletePolicy (defaults to safe_hardlink) and requires confirm_token when explicit confirmation is enabled.",
            "inputSchema": {
                "type": "object",
                "required": ["info_hash", "action"],
                "properties": {
                    "info_hash": { "type": "string" },
                    "action": { "type": "string", "enum": ["pause", "resume", "recheck", "remove"] },
                    "delete_policy": { "type": "string", "enum": ["safe_hardlink", "torrent_only", "force_delete"] },
                    "confirm_token": { "type": "string", "description": "Two-phase confirmation token required for destructive remove operations" }
                }
            }
        }),
        json!({
            "name": "monarr_diagnose_transfer",
            "description": "Composite read-only diagnostic correlating live transfer state, native_bt per-torrent stall attribution, Guardian HnR/hardlink classification, missing files, and actionable findings.",
            "inputSchema": {
                "type": "object",
                "required": ["query"],
                "properties": {
                    "query": { "type": "string", "description": "Info hash or case-insensitive torrent name substring" }
                }
            }
        }),
        json!({
            "name": "monarr_transfer_inspect",
            "description": "Inspect live details and bidirectional provenance (bound library items, per-file episode slots, (dev, ino) cross-seed siblings, HnR safety) for a transfer with optional file/peer pagination.",
            "inputSchema": {
                "type": "object",
                "required": ["info_hash"],
                "properties": {
                    "info_hash": { "type": "string" },
                    "files_limit": { "type": "integer", "minimum": 0, "maximum": 500, "default": 50 },
                    "files_offset": { "type": "integer", "minimum": 0, "default": 0 },
                    "peers_limit": { "type": "integer", "minimum": 0, "maximum": 250, "default": 50 }
                }
            }
        }),
        json!({
            "name": "monarr_transfer_bind",
            "description": "Manually bind or remap (info_hash, file_index) torrent file slots to a library catalog item and optional episode/season nodes (locked as manual_override).",
            "inputSchema": {
                "type": "object",
                "required": ["info_hash", "catalog_item_id"],
                "properties": {
                    "info_hash": { "type": "string" },
                    "catalog_item_id": { "type": "string" },
                    "node_ids": { "type": "array", "items": { "type": "string" } },
                    "file_index": { "type": "integer", "minimum": 0 },
                    "catalog_node_id": { "type": "string" },
                    "slots": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "required": ["file_index"],
                            "properties": {
                                "file_index": { "type": "integer", "minimum": 0 },
                                "catalog_node_id": { "type": "string" }
                            }
                        }
                    }
                }
            }
        }),
        json!({
            "name": "monarr_transfer_tune",
            "description": "Tune a transfer's category, tags, speed/ratio/seed limits, flags, save location, file priorities, or trackers.",
            "inputSchema": {
                "type": "object",
                "required": ["info_hash"],
                "properties": {
                    "info_hash": { "type": "string" },
                    "category": { "type": "string" },
                    "add_tags": { "type": "array", "items": { "type": "string" } },
                    "remove_tags": { "type": "array", "items": { "type": "string" } },
                    "download_limit_bps": { "type": "integer" },
                    "upload_limit_bps": { "type": "integer" },
                    "ratio_limit": { "type": "number" },
                    "seeding_time_limit_mins": { "type": "integer" },
                    "force_start": { "type": "boolean" },
                    "super_seeding": { "type": "boolean" },
                    "sequential_download": { "type": "boolean" },
                    "first_last_piece_prio": { "type": "boolean" },
                    "auto_tmm": { "type": "boolean" },
                    "location": { "type": "string" },
                    "file_ids": { "type": "array", "items": { "type": "integer" } },
                    "priority": { "type": "integer" },
                    "trackers": { "type": "object" },
                    "confirm_token": { "type": "string", "description": "Confirmation token returned by the preview call to authorize this action." }
                }
            }
        }),
        json!({
            "name": "monarr_transfer_limits",
            "description": "Read or update global BitTorrent download/upload speed limits and alt-speed mode.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "download_limit_bps": { "type": "integer" },
                    "upload_limit_bps": { "type": "integer" },
                    "alt_speed_enabled": { "type": "boolean" }
                }
            }
        }),
        json!({
            "name": "monarr_transfer_route",
            "description": "View or update per-tracker BitTorrent backend routing (e.g. switch passthepopcorn.me or broadcasthe.net between qbittorrent and native_bt).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "tracker": { "type": "string" },
                    "backend": { "type": "string", "enum": ["qbittorrent", "native_bt", "transmission", "usenet"] },
                    "remove_tracker": { "type": "string" },
                    "default_backend": { "type": "string", "enum": ["qbittorrent", "native_bt", "transmission", "usenet"] }
                }
            }
        }),
        json!({
            "name": "monarr_transfer_migrate",
            "description": "Losslessly migrate transfers between qbittorrent and native_bt (dry-run by default; set dry_run=false to execute).",
            "inputSchema": {
                "type": "object",
                "required": ["source_backend", "target_backend"],
                "properties": {
                    "source_backend": { "type": "string", "enum": ["qbittorrent", "native_bt", "transmission"] },
                    "target_backend": { "type": "string", "enum": ["qbittorrent", "native_bt", "transmission"] },
                    "tracker_filter": { "type": "string" },
                    "info_hashes": { "type": "array", "items": { "type": "string" } },
                    "dry_run": { "type": "boolean" },
                    "remove_source": { "type": "boolean" },
                    "skip_hash_check": { "type": "boolean" },
                    "start_paused": { "type": "boolean" },
                    "flip_tracker_route": { "type": "boolean" },
                    "confirm_token": { "type": "string", "description": "Confirmation token returned by the preview call to authorize this action." }
                }
            }
        }),
        json!({
            "name": "monarr_bt_telemetry",
            "description": "Inspect live telemetry, piece/tracker/wire counters, RSS/disk cache metrics, and runtime BTN/BEP-27 compliance audit for native_bt (paginated/compact by default).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "include_torrents": { "type": "boolean", "default": false, "description": "Include per-torrent telemetry entries (default false to keep responses compact)" },
                    "hash": { "type": "string", "description": "Filter per-torrent telemetry by info_hash substring (auto-enables include_torrents when set)" },
                    "state": { "type": "string", "description": "Filter per-torrent telemetry by state" },
                    "limit": { "type": "integer", "minimum": 0, "maximum": 250, "default": 50 },
                    "offset": { "type": "integer", "minimum": 0, "default": 0 },
                    "include_security_events": { "type": "boolean", "default": false, "description": "Include recent_security_events ring buffer (default false)" }
                }
            }
        }),
        json!({
            "name": "monarr_bt_telemetry_windows",
            "description": "Inspect the 60-window causal delta telemetry ring buffer, regime classifications, bottleneck hints, active canary state, and recent dial controller decisions.",
            "inputSchema": { "type": "object", "properties": {} }
        }),
        json!({
            "name": "monarr_bt_diagnose",
            "description": "Analyze native_bt telemetry, causal windows, dials, and RL state into actionable bottleneck findings (half-open dialing, disk write stalls, in-flight RAM pressure, picker scan cost, duplicate waste, and corrupt/protocol errors).",
            "inputSchema": { "type": "object", "properties": {} }
        }),
        json!({
            "name": "monarr_bt_dials_get",
            "description": "Inspect all 54 live atomic native_bt tuning dials (48 RL-tunable + 6 config-leashed operational caps), active LeashEnvelope, Discounted UCB1 contextual bandit RL Q-tables across 4 contexts (large_fast, small_swarm, slow_rare, seeding), reward EMA, and recent decisions. Pass include_specs=true for all 54 DialSpec metadata entries.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "include_specs": { "type": "boolean", "default": false, "description": "Include all 54 verbose DialSpec metadata descriptors (default false for compact responses)" }
                }
            }
        }),
        json!({
            "name": "monarr_bt_dials_tune",
            "description": "Apply a bounded dial patch under a time-bounded canary lease across the 54 native_bt dials (including seeding upload dials and EFT parameters, while strictly respecting the 6 config-leashed caps) or toggle deterministic + RL bandit auto-tuning.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "patch": {
                        "type": "object",
                        "additionalProperties": { "type": "integer", "minimum": 0 },
                        "description": "Map of dial key -> new integer value within DialSpec bounds and LeashEnvelope."
                    },
                    "canary_ttl_secs": { "type": "integer", "minimum": 15, "maximum": 900, "default": 120 },
                    "reason": { "type": "string" },
                    "auto_tune_enabled": { "type": "boolean" }
                }
            }
        }),
        json!({
            "name": "monarr_bt_dials_canary",
            "description": "Commit or manually roll back the active native_bt dial canary experiment.",
            "inputSchema": {
                "type": "object",
                "required": ["action"],
                "properties": {
                    "action": { "type": "string", "enum": ["commit", "rollback"] }
                }
            }
        }),
        json!({
            "name": "monarr_bt_rl_control",
            "description": "Inspect, toggle, or reset the native_bt 48-dial Discounted UCB1 contextual bandit RL controller (status, set_enabled, reset_context, reset_all) with 0600 persistence.",
            "inputSchema": {
                "type": "object",
                "required": ["action"],
                "properties": {
                    "action": { "type": "string", "enum": ["status", "set_enabled", "reset_context", "reset_all"] },
                    "context": { "type": "string", "enum": ["large_fast", "small_swarm", "slow_rare", "seeding"], "description": "Required when action='reset_context'" },
                    "enabled": { "type": "boolean", "description": "Required when action='set_enabled'" }
                }
            }
        }),
        json!({
            "name": "monarr_bt_strict_mode",
            "description": "Toggle native_bt strict private-tracker kill-switch (immediately closes DHT UDP socket and drops BEP-10/PEX when enabled).",
            "inputSchema": {
                "type": "object",
                "required": ["enabled"],
                "properties": {
                    "enabled": { "type": "boolean" },
                    "confirm_token": { "type": "string", "description": "Confirmation token returned by the preview call to authorize this action." }
                }
            }
        }),
        json!({
            "name": "monarr_transfer_reannounce",
            "description": "Trigger an immediate tracker reannounce for a transfer (subject to tracker min_interval safety).",
            "inputSchema": {
                "type": "object",
                "required": ["info_hash"],
                "properties": {
                    "info_hash": { "type": "string" }
                }
            }
        }),
        json!({
            "name": "monarr_transfer_pieces",
            "description": "Inspect run-length-encoded (RLE) piece state runs and summary counts (have, downloading, missing, total) for a native_bt transfer.",
            "inputSchema": {
                "type": "object",
                "required": ["info_hash"],
                "properties": {
                    "info_hash": { "type": "string" }
                }
            }
        }),
        json!({
            "name": "monarr_bt_peers_ban",
            "description": "Ban one or more peer IP addresses or IP:port endpoints across BitTorrent backends. Requires confirm_token when explicit confirmation is enabled.",
            "inputSchema": {
                "type": "object",
                "required": ["peers"],
                "properties": {
                    "peers": { "type": "array", "items": { "type": "string" }, "minItems": 1, "description": "List of IP addresses or IP:port peer endpoints to ban" },
                    "confirm_token": { "type": "string", "description": "Two-phase confirmation token returned by a preview call" }
                }
            }
        }),
        json!({
            "name": "monarr_bt_banned_ips",
            "description": "Read-only view of currently banned peer IP count, operator-banned IPs, and recent ban security events in native_bt.",
            "inputSchema": { "type": "object", "properties": {} }
        }),
        json!({
            "name": "monarr_transfer_queue_priority",
            "description": "Adjust a native_bt transfer's queue priority position (top, bottom, up, or down).",
            "inputSchema": {
                "type": "object",
                "required": ["info_hash", "action"],
                "properties": {
                    "info_hash": { "type": "string" },
                    "action": { "type": "string", "enum": ["top", "bottom", "up", "down"] }
                }
            }
        }),
        json!({
            "name": "monarr_queue_hygiene",
            "description": "Evaluate download queue hygiene (Cleanuperr/Decluttarr/Swaparr) for malware payloads, unregistered trackers, and stalled transfers while respecting HnR locks.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "dry_run": { "type": "boolean", "default": true },
                    "confirm_token": { "type": "string", "description": "Confirmation token returned by the preview call to authorize this action." }
                }
            }
        }),
        json!({
            "name": "monarr_transfer_blocklist",
            "description": "Blocklist a transfer by info_hash so it is never re-grabbed.",
            "inputSchema": {
                "type": "object",
                "required": ["info_hash"],
                "properties": {
                    "info_hash": { "type": "string" },
                    "reason": { "type": "string" },
                    "confirm_token": { "type": "string", "description": "Confirmation token returned by the preview call to authorize this action." }
                }
            }
        }),
        json!({
            "name": "monarr_queue_list",
            "description": "Inspect the live download activity queue correlated with tracked media items and HnR protection.",
            "inputSchema": { "type": "object", "properties": {} }
        }),
        json!({
            "name": "monarr_blocklist_list",
            "description": "List blocklisted releases (optionally filtered by catalog item_id).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "item_id": { "type": "string" }
                }
            }
        }),
        json!({
            "name": "monarr_bt_categories_tags",
            "description": "List native BitTorrent / qBittorrent categories (with save/download paths) and tags (read-only).",
            "inputSchema": { "type": "object", "properties": {} }
        }),
    ])
}
