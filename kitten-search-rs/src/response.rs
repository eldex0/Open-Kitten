//! Runtime-result validation and error recovery, ported from
//! `kitten-search/lib/connector-errors.mts`.

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::contract::{ConnectorContent, ConnectorResult, Json};

const UPSTREAM_ERROR_MESSAGE: &str = "The app did not return a confirmed result. The action may have completed; check before trying again.";

/// A `requestId` must be 1..=128 characters from `[A-Za-z0-9._:-]`.
fn is_valid_request_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | ':' | '-'))
}

/// Validates the `content` shape: an object with a `content` array whose items
/// each carry a string `type`, plus an optional `structuredContent`.
fn validate_content(raw: &Json) -> Option<ConnectorContent> {
    let object = raw.as_object()?;
    let content = object.get("content")?.as_array()?;
    for part in content {
        let part = part.as_object()?;
        if part.get("type").and_then(Json::as_str).is_none() {
            return None;
        }
    }
    Some(ConnectorContent {
        content: content.clone(),
        structured_content: object.get("structuredContent").cloned(),
    })
}

/// Validates and projects a raw runtime value onto [`ConnectorResult`].
/// Returns `None` when the value is not a confirmed result (the TS version
/// maps that to a `502 upstream_error`).
pub fn validate_result(raw: &Json) -> Option<ConnectorResult> {
    let object = raw.as_object()?;
    let status = object.get("status")?.as_str()?.to_owned();
    if status.is_empty() {
        return None;
    }
    let request_id = match object.get("requestId") {
        None | Some(Json::Null) => None,
        Some(Json::String(value)) if is_valid_request_id(value) => Some(value.clone()),
        _ => return None,
    };

    if status == "success" {
        // Success must not carry message or retryAfterMs.
        if object.contains_key("message") || object.contains_key("retryAfterMs") {
            return None;
        }
        let result = validate_content(object.get("result")?)?;
        Some(ConnectorResult {
            status,
            result: Some(result),
            message: None,
            request_id,
            retry_after_ms: None,
        })
    } else {
        let message = object.get("message")?.as_str()?;
        if message.is_empty() {
            return None;
        }
        let retry_after_ms = match object.get("retryAfterMs") {
            None | Some(Json::Null) => None,
            Some(Json::Number(number)) if number.as_i64().is_some_and(|n| n >= 0) => {
                Some(number.as_u64().unwrap())
            }
            _ => return None,
        };
        let result = match object.get("result") {
            None | Some(Json::Null) => None,
            Some(value) => Some(validate_content(value)?),
        };
        Some(ConnectorResult {
            status,
            result,
            message: Some(message.to_owned()),
            request_id,
            retry_after_ms,
        })
    }
}

/// Projects a runtime value onto an HTTP `(status, body)` response.
pub fn connector_response(raw: &Json) -> (u16, Json) {
    match validate_result(raw) {
        Some(result) => (
            200,
            serde_json::to_value(&result).expect("ConnectorResult is serializable"),
        ),
        None => (
            502,
            json!({ "status": "upstream_error", "message": UPSTREAM_ERROR_MESSAGE }),
        ),
    }
}

/// A recovery action presented for a `reauthentication_required` failure.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecoveryAction {
    pub label: String,
    pub href: String,
}

/// Presentation-only recovery for a connector error.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recovery {
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action: Option<RecoveryAction>,
}

/// Builds a recovery view. Only `reauthentication_required` proves that consent
/// is missing and that replaying is safe, so only it gets an action.
pub fn error_recovery(
    status: &str,
    message: &str,
    connector_name: &str,
    reconnect_href: &str,
) -> Recovery {
    if status == "reauthentication_required" {
        Recovery {
            message: message.to_owned(),
            action: Some(RecoveryAction {
                label: format!("Connect {connector_name}"),
                href: reconnect_href.to_owned(),
            }),
        }
    } else {
        Recovery {
            message: message.to_owned(),
            action: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn validates_a_success_result() {
        let raw = json!({
            "status": "success",
            "requestId": "abc-123",
            "result": {
                "content": [{"type": "text", "text": "hi"}],
                "structuredContent": {"n": 1}
            }
        });
        let result = validate_result(&raw).unwrap();
        assert!(result.is_success());
        assert_eq!(result.request_id.as_deref(), Some("abc-123"));
        assert_eq!(result.result.unwrap().content.len(), 1);
    }

    #[test]
    fn rejects_success_with_extra_fields_or_bad_content() {
        assert!(validate_result(&json!({
            "status": "success",
            "result": {"content": []},
            "message": "nope"
        }))
        .is_none());
        assert!(validate_result(&json!({
            "status": "success",
            "result": {"content": [{"no_type": true}]}
        }))
        .is_none());
    }

    #[test]
    fn validates_a_failure_result() {
        let raw = json!({
            "status": "rate_limited",
            "message": "slow down",
            "retryAfterMs": 1000
        });
        let result = validate_result(&raw).unwrap();
        assert!(!result.is_success());
        assert_eq!(result.message.as_deref(), Some("slow down"));
        assert_eq!(result.retry_after_ms, Some(1000));
    }

    #[test]
    fn rejects_bad_request_id_and_negative_retry() {
        assert!(validate_result(&json!({"status": "tool_error", "message": "x", "requestId": "bad id!"})).is_none());
        assert!(validate_result(&json!({"status": "tool_error", "message": "x", "retryAfterMs": -1})).is_none());
    }

    #[test]
    fn maps_invalid_to_502_upstream_error() {
        let (status, body) = connector_response(&json!({"nonsense": true}));
        assert_eq!(status, 502);
        assert_eq!(body["status"], "upstream_error");
    }

    #[test]
    fn recovery_only_acts_on_reauthentication() {
        let recovery = error_recovery(
            "reauthentication_required",
            "please reconnect",
            "Kitten Search",
            "/connect",
        );
        assert_eq!(
            recovery.action.as_ref().unwrap().label,
            "Connect Kitten Search"
        );
        assert!(error_recovery("rate_limited", "slow down", "X", "/c")
            .action
            .is_none());
    }
}
