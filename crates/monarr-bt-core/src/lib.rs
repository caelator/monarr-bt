#![forbid(unsafe_code)]

pub mod config;
pub mod error;
pub mod events;
pub mod net;
pub mod policy;
pub mod secret;
pub mod traits;
pub mod types;

pub use config::{BtNativeConfig, EncryptionMode, McpConfig, PrivateTrackerMode};
pub use error::{ModuleUnavailableReason, MonarrError, Result};
pub use events::{EventBus, MonarrEvent};
pub use net::{
    canonicalize_ip, is_globally_routable_v4, is_globally_routable_v6, is_ip_blocked,
    is_link_local_or_metadata_ip, is_non_public_ip, is_restricted_hostname,
    parse_xff_right_to_left, resolve_client_ip, IpScopePolicy,
};
pub use policy::{
    host_matches_domain, is_immutable_btn_tracker_domain, is_strict_whitelist_tracker_domain,
    IMMUTABLE_BTN_TRACKER_DOMAINS, STRICT_WHITELIST_TRACKER_DOMAINS,
};
pub use secret::{
    is_dangerous_invisible_or_bidi, redact_audit_detail, redact_embedded_urls, redact_json_secrets,
    redact_json_value_deep, redact_url_secrets, strip_dangerous_invisible_and_control,
    SecretString,
};
pub use traits::{Module, TransferBackend};
pub use types::*;
pub use zeroize::Zeroizing;
