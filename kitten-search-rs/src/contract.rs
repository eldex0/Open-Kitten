//! The "Sites Dispatch" connector contract, ported from
//! `kitten-search/lib/connector-contract.mts`.
//!
//! Defines the JSON value type, the connector result/content/context shapes,
//! and the sanitization applied to a runtime-provided context.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// The recursive JSON value type (TypeScript's `Json`).
pub type Json = Value;

/// Connector failure statuses (excluding `success`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectorFailureStatus {
    InvalidRequest,
    RequestContextExpired,
    ReauthenticationRequired,
    ConnectorAccessDisabled,
    ToolNotFound,
    ToolNotAllowed,
    RateLimited,
    ToolError,
    UpstreamError,
    InternalError,
    BindingUnavailable,
}

impl ConnectorFailureStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::InvalidRequest => "invalid_request",
            Self::RequestContextExpired => "request_context_expired",
            Self::ReauthenticationRequired => "reauthentication_required",
            Self::ConnectorAccessDisabled => "connector_access_disabled",
            Self::ToolNotFound => "tool_not_found",
            Self::ToolNotAllowed => "tool_not_allowed",
            Self::RateLimited => "rate_limited",
            Self::ToolError => "tool_error",
            Self::UpstreamError => "upstream_error",
            Self::InternalError => "internal_error",
            Self::BindingUnavailable => "binding_unavailable",
        }
    }
}

/// The content returned by a successful connector action.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ConnectorContent {
    pub content: Vec<Json>,
    #[serde(rename = "structuredContent", skip_serializing_if = "Option::is_none")]
    pub structured_content: Option<Json>,
}

/// A connector invocation outcome. `status == "success"` selects the success
/// shape; anything else is a failure.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ConnectorResult {
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<ConnectorContent>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(rename = "requestId", skip_serializing_if = "Option::is_none")]
    pub request_id: Option<String>,
    #[serde(rename = "retryAfterMs", skip_serializing_if = "Option::is_none")]
    pub retry_after_ms: Option<u64>,
}

impl ConnectorResult {
    pub fn is_success(&self) -> bool {
        self.status == "success"
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ConnectorPolicy {
    Enabled,
    Disabled,
}

/// One tool advertised by a connector.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ConnectorTool {
    #[serde(rename = "actionName")]
    pub action_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub input_schema: Map<String, Json>,
}

/// One connector and its policy/cached tool metadata.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ConnectorInfo {
    #[serde(rename = "connectorId")]
    pub connector_id: String,
    pub policy: ConnectorPolicy,
    pub tools: Option<Vec<ConnectorTool>>,
}

/// A sanitized connector context.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum ConnectorContext {
    Success { connectors: Vec<ConnectorInfo> },
    RequestContextExpired,
    InternalError,
    BindingUnavailable,
    UpstreamError,
}

fn invalid() -> String {
    "Invalid connector context".to_owned()
}

/// Validates and projects a runtime-provided context value onto
/// [`ConnectorContext`], mirroring `createConnectors().getContext()`.
///
/// Returns `Err` when the `success` shape is malformed (the TS version throws
/// and the caller maps that to `upstream_error`).
pub fn sanitize_context(raw: &Json) -> Result<ConnectorContext, String> {
    let object = raw.as_object().ok_or_else(invalid)?;
    let status = object.get("status").and_then(Json::as_str).unwrap_or("");
    if status == "success" {
        let connectors = object
            .get("connectors")
            .and_then(Json::as_array)
            .ok_or_else(invalid)?;
        let mut infos = Vec::with_capacity(connectors.len());
        for connector in connectors {
            let c = connector.as_object().ok_or_else(invalid)?;
            let connector_id = c
                .get("connectorId")
                .and_then(Json::as_str)
                .ok_or_else(invalid)?
                .to_owned();
            let policy = match c.get("policy").and_then(Json::as_str) {
                Some("enabled") => ConnectorPolicy::Enabled,
                Some("disabled") => ConnectorPolicy::Disabled,
                _ => return Err(invalid()),
            };
            let tools = match c.get("tools") {
                None | Some(Json::Null) => None,
                Some(Json::Array(items)) => {
                    let mut tools = Vec::with_capacity(items.len());
                    for item in items {
                        let t = item.as_object().ok_or_else(invalid)?;
                        let action_name = t
                            .get("actionName")
                            .and_then(Json::as_str)
                            .ok_or_else(invalid)?
                            .to_owned();
                        let description = t
                            .get("description")
                            .and_then(Json::as_str)
                            .map(str::to_owned);
                        let input_schema = t
                            .get("inputSchema")
                            .and_then(Json::as_object)
                            .ok_or_else(invalid)?
                            .clone();
                        tools.push(ConnectorTool {
                            action_name,
                            description,
                            input_schema,
                        });
                    }
                    Some(tools)
                }
                _ => return Err(invalid()),
            };
            infos.push(ConnectorInfo {
                connector_id,
                policy,
                tools,
            });
        }
        Ok(ConnectorContext::Success { connectors: infos })
    } else {
        Ok(match status {
            "request_context_expired" => ConnectorContext::RequestContextExpired,
            "internal_error" => ConnectorContext::InternalError,
            "binding_unavailable" => ConnectorContext::BindingUnavailable,
            _ => ConnectorContext::UpstreamError,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn sanitizes_a_success_context() {
        let raw = json!({
            "status": "success",
            "connectors": [{
                "connectorId": "search",
                "policy": "enabled",
                "tools": [{
                    "actionName": "query",
                    "description": "Run a search",
                    "inputSchema": { "type": "object" }
                }]
            }]
        });
        match sanitize_context(&raw).unwrap() {
            ConnectorContext::Success { connectors } => {
                assert_eq!(connectors.len(), 1);
                assert_eq!(connectors[0].connector_id, "search");
                assert_eq!(connectors[0].policy, ConnectorPolicy::Enabled);
                let tools = connectors[0].tools.as_ref().unwrap();
                assert_eq!(tools[0].action_name, "query");
                assert_eq!(tools[0].description.as_deref(), Some("Run a search"));
            }
            other => panic!("expected success, got {other:?}"),
        }
    }

    #[test]
    fn maps_failure_statuses() {
        assert_eq!(
            sanitize_context(&json!({"status": "internal_error"})).unwrap(),
            ConnectorContext::InternalError
        );
        assert_eq!(
            sanitize_context(&json!({"status": "binding_unavailable"})).unwrap(),
            ConnectorContext::BindingUnavailable
        );
        assert_eq!(
            sanitize_context(&json!({"status": "nonsense"})).unwrap(),
            ConnectorContext::UpstreamError
        );
    }

    #[test]
    fn rejects_malformed_success_shape() {
        assert!(sanitize_context(&json!({"status": "success"})).is_err());
        assert!(sanitize_context(&json!({"status": "success", "connectors": [{"connectorId": "x"}]})).is_err());
        assert!(sanitize_context(&json!({
            "status": "success",
            "connectors": [{"connectorId": "x", "policy": "maybe", "tools": null}]
        }))
        .is_err());
    }
}
