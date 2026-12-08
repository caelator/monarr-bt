/// Tracker domains belonging to BroadcasTheNet (BTN), which must remain immutably blocked
/// from `monarr-bt` native BitTorrent network contact under all runtime configurations.
pub const IMMUTABLE_BTN_TRACKER_DOMAINS: &[&str] = &["broadcasthe.net", "landof.tv"];

/// Strict-whitelist private tracker domains requiring explicit staff approval and an
/// external whitelisted BitTorrent client (or explicit non-BTN override acknowledgment).
pub const STRICT_WHITELIST_TRACKER_DOMAINS: &[&str] =
    &["broadcasthe.net", "landof.tv", "passthepopcorn.me"];

fn normalize_host_or_domain(raw: &str, strip_leading_dot: bool) -> String {
    let mut s = raw.trim();
    if let Some(rest) = s.strip_prefix('[') {
        if let Some((inside, _)) = rest.split_once(']') {
            s = inside;
        }
    } else if let Some((head, port)) = s.rsplit_once(':') {
        if !head.contains(':') && port.bytes().all(|b| b.is_ascii_digit()) {
            s = head;
        }
    }
    let s = s.trim().trim_end_matches('.');
    let s = if strip_leading_dot {
        s.trim_start_matches('.')
    } else {
        s
    };
    s.to_ascii_lowercase()
}

/// Returns `true` when `host` equals `domain` or is a subdomain of `domain`
/// (case-insensitive, trailing-dot safe, and optional `:port`-stripping).
pub fn host_matches_domain(host: &str, domain: &str) -> bool {
    let h = normalize_host_or_domain(host, false);
    let d = normalize_host_or_domain(domain, true);
    !d.is_empty() && (h == d || h.ends_with(&format!(".{d}")))
}

/// Returns `true` when `host` matches an immutable BTN tracker domain (`broadcasthe.net` or `landof.tv`).
pub fn is_immutable_btn_tracker_domain(host: &str) -> bool {
    IMMUTABLE_BTN_TRACKER_DOMAINS
        .iter()
        .any(|domain| host_matches_domain(host, domain))
}

/// Returns `true` when `host` matches any strict-whitelist tracker domain (`broadcasthe.net`, `landof.tv`, `passthepopcorn.me`).
pub fn is_strict_whitelist_tracker_domain(host: &str) -> bool {
    STRICT_WHITELIST_TRACKER_DOMAINS
        .iter()
        .any(|domain| host_matches_domain(host, domain))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_matches_domain_and_btn_strict_helpers_enforce_boundaries() {
        assert!(host_matches_domain("landof.tv", "landof.tv"));
        assert!(host_matches_domain("TRACKER.LANDOF.TV.", "landof.tv"));
        assert!(host_matches_domain("tracker.landof.tv.:8443", "landof.tv"));
        assert!(host_matches_domain(
            "sub.passthepopcorn.me",
            ".passthepopcorn.me."
        ));
        assert!(!host_matches_domain("evil-landof.tv", "landof.tv"));
        assert!(!host_matches_domain("landof.tv.evil.com", "landof.tv"));
        assert!(!host_matches_domain("", "landof.tv"));
        assert!(!host_matches_domain("landof.tv", ""));

        assert!(is_immutable_btn_tracker_domain("broadcasthe.net"));
        assert!(is_immutable_btn_tracker_domain("irc.broadcasthe.net."));
        assert!(is_immutable_btn_tracker_domain("tracker.landof.tv:443"));
        assert!(!is_immutable_btn_tracker_domain("passthepopcorn.me"));
        assert!(!is_immutable_btn_tracker_domain("notbroadcasthe.net"));

        assert!(is_strict_whitelist_tracker_domain("broadcasthe.net"));
        assert!(is_strict_whitelist_tracker_domain("landof.tv"));
        assert!(is_strict_whitelist_tracker_domain(
            "please.passthepopcorn.me"
        ));
        assert!(!is_strict_whitelist_tracker_domain(
            "fake-passthepopcorn.me"
        ));
    }
}
