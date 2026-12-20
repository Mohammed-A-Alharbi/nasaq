# nasaq-mcp

The MCP client (layer 2). It runs the `mcp` method of a capability
([pipeline.md §10.9](../../docs/plan/pipeline.md), [ADR 0014](../../docs/adr/0014-capabilities-and-methods.md)):
a Hirfa connection's `mcp = { url, headers }` or `mcp = { command, args, env }`
([hiraf/README.md](../../hiraf/README.md), "Capabilities") becomes a `Server`, its `${field}`
placeholders are filled in from the connection's values, and `Client` lists and calls the server's tools.

```rust
let server = connection_mcp.expand(&fields)?;            // ${key} → value from the keychain
let mut client = Client::connect(&server, &http, Duration::from_secs(30)).await?;
let tools = client.list_tools().await?;                    // every page
let result = client.call_tool("search", json!({ "query": "nasaq" }), Duration::from_secs(60)).await?;
// result.text, result.images, result.structured, result.is_error
client.close().await;
```

## Protocol

- **Speaks** MCP `2026-07-28` (stateless: each request carries `_meta` with the protocol version,
  `clientInfo` and `clientCapabilities`; `server/discover` gives the server's versions, name and
  instructions; results carry `resultType`).
- **Falls back** to the `initialize` / `notifications/initialized` handshake for servers on
  `2025-11-25`, `2025-06-18`, `2025-03-26` or `2024-11-05`, following the spec's dual-era rules:
  - stdio: probe with `server/discover`; a result or a modern error (`-32022`, `-32021`, `-32020`)
    means modern; any other error, or no answer within half the connect timeout, means legacy.
  - HTTP: a `400`/`404`/`405` without a modern JSON-RPC error body, or a non-modern JSON-RPC error,
    means legacy.
- `tools/list` follows `nextCursor` to the end. `tools/call` joins text blocks into `text` (plus the
  text of embedded resources and a line per resource link), decodes images, and keeps
  `structuredContent` and `isError`. Protocol errors are `McpError::Protocol { code, message }`.
- NASAQ declares no client capabilities. Legacy `ping` requests are answered; other server requests
  get "method not found". A modern `input_required` result is `McpError::Unsupported`.

## Transports

- **stdio**: the command is started through `nasaq_platform::process::spawn` (Job Object on
  Windows, process group on Unix), so the server and everything it starts stop when the client is
  closed or dropped. On Windows a bare name is looked up with `PATHEXT` (`npx` → `npx.cmd`). One JSON
  message per line; the last 16 KiB of stderr are kept (`Client::stderr_tail`) and its end goes into
  the error when the server stops. A timed-out request gets `notifications/cancelled`.
- **Streamable HTTP**: POST with `Accept: application/json, text/event-stream`; JSON or SSE answers.
  Modern servers get `MCP-Protocol-Version`, `Mcp-Method`, `Mcp-Name` and the `Mcp-Param-*` headers
  from `x-mcp-header` annotations (tools with invalid annotations are left out and listed in
  `Client::rejected_tools`; a `HeaderMismatch` refreshes the list and retries once). Legacy servers
  get their `Mcp-Session-Id`, `MCP-Protocol-Version` after `initialize`, and a `DELETE` on close.
  The old HTTP+SSE transport is not supported.

## Secrets

Header and environment values may hold keys: the caller passes them in (from the keychain), they are
never read from files, and every error text and `stderr_tail` shows `[redacted]` in their place
(values of 4 characters or more, and each word of them). URLs are left out of network errors. Keep
secrets out of `args`: they show in process lists and aren't redacted.

## Tests

`cargo test -p nasaq-mcp` runs everything with no network and no external programs, the same on
Windows and Linux:

- `tests/stdio.rs` starts `src/bin/fake-mcp-server.rs` (built by Cargo for the tests and found
  through `CARGO_BIN_EXE_fake-mcp-server`; not shipped, only `nasaq-cli` is). It covers modern and
  legacy servers, a legacy server that stays silent before `initialize`, two-page tool lists, text,
  image and error results, timeouts (and the late answer being skipped), a crash with a redacted
  secret in stderr, and that dropping or closing the client stops the server and its child process.
- `tests/http.rs` runs a small HTTP server on `127.0.0.1` answering JSON and SSE: modern headers and
  `_meta`, `x-mcp-header`, the header-mismatch retry, a legacy session with a server `ping`, a 401
  whose body echoes the key, timeouts and an unreachable server.
