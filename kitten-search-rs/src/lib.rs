//! Kitten Search — connector contract and response validation, ported to Rust.
//!
//! This crate carries the domain logic from the TypeScript `kitten-search`
//! starter (`lib/connector-contract.mts`, `lib/connector-errors.mts`). The
//! generic shadcn/React UI components are replaced by a Rust web framework's
//! component ecosystem rather than ported one-to-one.

pub mod contract;
pub mod response;

pub use contract::{
    sanitize_context, ConnectorContent, ConnectorContext, ConnectorFailureStatus, ConnectorInfo,
    ConnectorPolicy, ConnectorResult, ConnectorTool, Json,
};
pub use response::{
    connector_response, error_recovery, validate_result, Recovery, RecoveryAction,
};
