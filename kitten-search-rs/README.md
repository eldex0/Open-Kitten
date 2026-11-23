# kitten-search-rs

Rust port of the domain logic from the `kitten-search` TypeScript starter.

## What is ported

The TypeScript `kitten-search` app is a Next.js/React starter ("site creator")
whose ~7 900 lines are almost entirely generic shadcn/ui components (Base UI,
Radix UI) plus the framework scaffolding. The unique, valuable logic is the
**Sites Dispatch connector contract**, which is ported here and unit-tested:

| TypeScript source | Rust module | Notes |
|---|---|---|
| `lib/connector-contract.mts` | [`contract.rs`](src/contract.rs) | `Json`, result/content/context types, `sanitize_context` |
| `lib/connector-errors.mts` | [`response.rs`](src/response.rs) | `validate_result`, `connector_response`, `error_recovery` |
| `lib/connector-context.ts` | — | `AsyncLocalStorage` propagation is replaced by explicit context passing (no implicit thread-local state) |
| `lib/connectors.ts` | — | thin wrapper; the equivalent is a per-request `Connectors` value |

`db/schema.ts` is empty in the starter (no Drizzle tables), so there is nothing
to port on the persistence side.

## Why the UI is not ported one-to-one

The React UI is a copy-paste component library (64 shadcn/ui files). A Rust
frontend uses its own component ecosystem, so those are **replaced, not
translated**. The recommended approach:

- **Frontend**: [Leptos](https://leptos.dev/) (isomorphic, closest to the
  Next.js server-component model) or [Dioxus](https://dioxuslabs.com/).
- **Backend**: [axum](https://github.com/tokio-rs/axum) serving the connector
  endpoint. The endpoint body is one line of glue over
  [`connector_response`](src/response.rs):

```rust,ignore
async fn invoke(Json(body): Json<serde_json::Value>) -> (StatusCode, Json<serde_json::Value>) {
    let (status, json) = kitten_search::connector_response(&body);
    (StatusCode::from_u16(status).unwrap(), Json(json))
}
```

## Build

```powershell
cargo test --manifest-path kitten-search-rs/Cargo.toml
```
