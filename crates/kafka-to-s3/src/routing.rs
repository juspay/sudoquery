//! Lenient routing parse (D17) and quarantine classification (D12).

use chrono::{DateTime, Timelike, Utc};
use serde::Deserialize;

/// S3 segregation key: one file per `(org, workspace_id, dt, hour)` per flush (D3).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct GroupKey {
    pub org: String,
    pub workspace_id: String,
    /// UTC bucket date, `YYYY-MM-DD`.
    pub dt: String,
    /// UTC bucket hour, 0-23.
    pub hour: u32,
}

/// Where a consumed payload routes: a group key, or quarantine.
#[derive(Debug, PartialEq)]
pub enum Classification {
    Routed(GroupKey),
    Quarantined(QuarantineReason),
}

/// Why a payload cannot be routed (D12).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuarantineReason {
    /// Payload is not valid JSON.
    InvalidJson,
    /// `org_id` is missing or empty.
    MissingOrgId,
    /// Neither `arrived_at` nor `occurred_at` is present and parseable (D6).
    MissingTimestamp,
}

/// Classify a raw Kafka payload into its archive destination.
///
/// Quarantined payloads are logged (`error!`) here; they still count toward the batch
/// cycle and have their offsets committed past (D12 poison-pill protection).
pub fn classify(payload: &[u8]) -> Classification {
    let raw: RawRoutingMeta = match serde_json::from_slice(payload) {
        Ok(raw) => raw,
        Err(error) => {
            tracing::error!(
                error = %error,
                bytes = payload.len(),
                preview = %preview(payload),
                "quarantining payload: not valid JSON"
            );
            return Classification::Quarantined(QuarantineReason::InvalidJson);
        }
    };
    let Some(org) = non_empty(raw.org_id) else {
        tracing::error!(
            bytes = payload.len(),
            preview = %preview(payload),
            "quarantining payload: org_id missing"
        );
        return Classification::Quarantined(QuarantineReason::MissingOrgId);
    };
    let Some(bucket) = hour_bucket(raw.arrived_at.as_deref(), raw.occurred_at.as_deref()) else {
        tracing::error!(
            org,
            bytes = payload.len(),
            "quarantining payload: no parseable arrived_at or occurred_at"
        );
        return Classification::Quarantined(QuarantineReason::MissingTimestamp);
    };
    let workspace_id = match non_empty(raw.workspace_id) {
        Some(workspace_id) => workspace_id,
        None => {
            tracing::warn!(org, "workspace_id missing; routing to 'default' (D11)");
            "default".to_string()
        }
    };
    Classification::Routed(GroupKey {
        org,
        workspace_id,
        dt: bucket.format("%Y-%m-%d").to_string(),
        hour: bucket.hour(),
    })
}

/// Lenient parse projection of a canonical event: only routing fields, unknown
/// fields ignored (D17). Timestamps stay strings here so one bad field degrades
/// gracefully instead of failing the whole parse.
#[derive(Deserialize)]
struct RawRoutingMeta {
    arrived_at: Option<String>,
    occurred_at: Option<String>,
    org_id: Option<String>,
    workspace_id: Option<String>,
}

/// Resolve the hour-bucket timestamp: `arrived_at` UTC, else `occurred_at` with a
/// warning; `None` when neither is usable (D6).
fn hour_bucket(arrived_at: Option<&str>, occurred_at: Option<&str>) -> Option<DateTime<Utc>> {
    if let Some(arrived) = parse_timestamp(arrived_at) {
        return Some(arrived);
    }
    let fallback = parse_timestamp(occurred_at);
    if fallback.is_some() {
        tracing::warn!("arrived_at absent or unparseable; bucketing by occurred_at");
    }
    fallback
}

fn parse_timestamp(value: Option<&str>) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(value?)
        .ok()
        .map(|timestamp| timestamp.with_timezone(&Utc))
}

fn non_empty(value: Option<String>) -> Option<String> {
    value.filter(|value| !value.is_empty())
}

/// Capped lossy preview for quarantine diagnostics.
fn preview(payload: &[u8]) -> String {
    let cap = payload.len().min(64);
    String::from_utf8_lossy(&payload[..cap]).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn classify_str(payload: &str) -> Classification {
        classify(payload.as_bytes())
    }

    #[test]
    fn valid_event_routes_by_arrived_at() {
        let classification = classify_str(
            r#"{"id":"e1","org_id":"org-1","workspace_id":"workspace-9",
                "occurred_at":"garbage-timestamp","arrived_at":"2026-09-24T03:35:00Z"}"#,
        );
        let Classification::Routed(key) = classification else {
            panic!("expected routed, got {classification:?}");
        };
        assert_eq!(key.org, "org-1");
        assert_eq!(key.workspace_id, "workspace-9");
        assert_eq!(key.dt, "2026-09-24");
        assert_eq!(key.hour, 3);
    }

    #[test]
    fn arrived_at_offset_is_converted_to_utc() {
        let classification = classify_str(
            r#"{"org_id":"o","occurred_at":"2026-09-24T10:00:00Z","arrived_at":"2026-09-24T09:05:00+05:30"}"#,
        );
        let Classification::Routed(key) = classification else {
            panic!("expected routed, got {classification:?}");
        };
        assert_eq!(key.dt, "2026-09-24");
        assert_eq!(key.hour, 3); // 09:05+05:30 == 03:35Z
    }

    #[test]
    fn absent_arrived_at_falls_back_to_occurred_at() {
        let classification = classify_str(r#"{"org_id":"o","occurred_at":"2026-01-02T23:59:59Z"}"#);
        let Classification::Routed(key) = classification else {
            panic!("expected routed, got {classification:?}");
        };
        assert_eq!(key.dt, "2026-01-02");
        assert_eq!(key.hour, 23);
    }

    #[test]
    fn unparseable_arrived_at_falls_back_to_occurred_at() {
        let classification = classify_str(
            r#"{"org_id":"o","occurred_at":"2026-01-02T23:59:59Z","arrived_at":"nope"}"#,
        );
        let Classification::Routed(key) = classification else {
            panic!("expected routed, got {classification:?}");
        };
        assert_eq!(key.hour, 23);
    }

    #[test]
    fn missing_workspace_id_defaults() {
        let classification = classify_str(r#"{"org_id":"o","occurred_at":"2026-01-02T23:59:59Z"}"#);
        let Classification::Routed(key) = classification else {
            panic!("expected routed, got {classification:?}");
        };
        assert_eq!(key.workspace_id, "default");
    }

    #[test]
    fn missing_org_id_quarantines() {
        let classification = classify_str(r#"{"occurred_at":"2026-01-02T23:59:59Z"}"#);
        assert_eq!(
            classification,
            Classification::Quarantined(QuarantineReason::MissingOrgId)
        );
    }

    #[test]
    fn empty_org_id_quarantines() {
        let classification = classify_str(r#"{"org_id":"","occurred_at":"2026-01-02T23:59:59Z"}"#);
        assert_eq!(
            classification,
            Classification::Quarantined(QuarantineReason::MissingOrgId)
        );
    }

    #[test]
    fn non_json_payload_quarantines() {
        assert_eq!(
            classify_str("not json at all"),
            Classification::Quarantined(QuarantineReason::InvalidJson)
        );
        assert_eq!(
            classify(b"\xff\xfe\x00binary"),
            Classification::Quarantined(QuarantineReason::InvalidJson)
        );
        assert_eq!(
            classify(b""),
            Classification::Quarantined(QuarantineReason::InvalidJson)
        );
    }

    #[test]
    fn missing_or_unparseable_timestamps_quarantine() {
        for payload in [
            r#"{"org_id":"o"}"#,
            r#"{"org_id":"o","occurred_at":"garbage"}"#,
            r#"{"org_id":"o","arrived_at":"garbage","occurred_at":"also-garbage"}"#,
        ] {
            assert_eq!(
                classify_str(payload),
                Classification::Quarantined(QuarantineReason::MissingTimestamp),
                "{payload}"
            );
        }
    }

    #[test]
    fn unknown_fields_are_ignored() {
        let classification = classify_str(
            r#"{"envelop_version":"1.0","id":"x","name":"n","anon_id":"a",
                "future_field":{"nested":[1,2,3]},"org_id":"o","workspace_id":"p",
                "occurred_at":"2026-03-04T05:06:07Z","arrived_at":"2026-03-04T05:06:08Z"}"#,
        );
        let Classification::Routed(key) = classification else {
            panic!("expected routed, got {classification:?}");
        };
        assert_eq!(
            key,
            GroupKey {
                org: "o".to_string(),
                workspace_id: "p".to_string(),
                dt: "2026-03-04".to_string(),
                hour: 5,
            }
        );
    }
}
