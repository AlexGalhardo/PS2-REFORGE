//! MCP server of REFORGEON (EPIC-019): a thin wrapper over the core, spoken over standard input and
//! output only.
//!
//! # The `rmcp` 3.12.0 API that the handler needs (recorded by `TASK-350`)
//!
//! All paths are in the `rmcp` crate with the features `server` and `transport-io`.
//!
//! | Need | Name | Source file of the pin |
//! | --- | --- | --- |
//! | The server trait | `ServerHandler` (`get_info`, `initialize`, `list_tools`, `call_tool`, `list_resources`, `read_resource`, `on_cancelled`, `on_progress`, `on_initialized`) | `handler/server.rs` |
//! | Server identity and capabilities | `model::ServerConfig` (an alias of `InitializeResult`: `new(capabilities)`, `with_instructions`, `with_server_info`), `model::ServerCapabilities::builder()`, `model::Implementation::new(name, version)` | `model.rs` |
//! | Start from a reader and a writer | `ServiceExt::serve(self, (reader, writer))`, with any `AsyncRead` and `AsyncWrite`; also `service::serve_server` and `serve_server_with_ct` | `service.rs`, `service/server.rs`, `transport/async_rw.rs` |
//! | The running service | `service::RunningService`: `waiting()` (returns `QuitReason`), `cancel()`, `peer()`, `peer_info()` | `service.rs` |
//! | Tools | `model::CallToolRequestParams`, `model::CallToolResult::error` (a tool error that the client reads), `model::ListToolsResult`, `model::Tool` | `model.rs`, `model/tool.rs` |
//! | Resources | `model::ReadResourceRequestParams`, `model::ListResourcesResult` | `model.rs` |
//! | Cancellation notice | `ServerHandler::on_cancelled(CancelledNotificationParam, NotificationContext)`; `RequestContext::ct` is the cancellation token of one request | `handler/server.rs`, `service.rs` |
//! | Progress | `Peer::notify_progress(ProgressNotificationParam)`; the token comes from `RequestContext::meta` | `service/server.rs`, `service.rs` |
//! | Protocol errors | `rmcp::ErrorData` (the type of the trait's `Err` side), `ErrorData::method_not_found` and the other constructors | `error.rs`, `model.rs` |
//! | Framing | `JsonRpcMessageCodec::new_with_max_length` exists in `transport/async_rw.rs`; the plan puts the bounded reader of `TASK-354` in front of the transport instead | `transport/async_rw.rs` |
//!
//! The handshake is answered by the default `initialize` of the trait, which negotiates the protocol
//! version, and the library writes through `tracing`, which this crate gives no subscriber.

use std::path::PathBuf;

pub mod limits;
pub mod redact;

pub use redact::{RedactContext, redact_value};

use rmcp::ServerHandler;
use rmcp::ServiceExt;
use rmcp::model::{Implementation, ServerCapabilities, ServerConfig};
use tokio::io::{AsyncRead, AsyncWrite};

/// Options of one server process.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerOptions {
	/// Data directory of the core.
	pub data_dir: PathBuf,
	/// Refuse every network use.
	pub offline: bool,
	/// List and allow the mutating tools.
	pub allow_mutating: bool,
	/// List and allow the destructive tool (needs `allow_mutating`).
	pub allow_destructive: bool,
}

/// Why the server stopped with an error. The text holds no path.
#[derive(Debug, PartialEq, Eq)]
pub enum ServeError {
	/// The protocol transport failed.
	Transport,
}

impl std::fmt::Display for ServeError {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		match self {
			Self::Transport => f.write_str("the protocol transport failed"),
		}
	}
}

impl std::error::Error for ServeError {}

/// The handler of the stub: it answers the handshake and offers no tool yet.
struct Stub;

impl ServerHandler for Stub {
	fn get_info(&self) -> ServerConfig {
		ServerConfig::new(ServerCapabilities::default()).with_server_info(Implementation::new(
			"reforgeon-mcp",
			env!("CARGO_PKG_VERSION"),
		))
	}
}

/// Serves the protocol over `input` and `output` until the input closes.
///
/// # Errors
/// [`ServeError::Transport`] when the handshake or the transport fails.
pub async fn serve<R, W>(options: ServerOptions, input: R, output: W) -> Result<(), ServeError>
where
	R: AsyncRead + Unpin + Send + 'static,
	W: AsyncWrite + Unpin + Send + 'static,
{
	let _ = options;
	let running = Stub
		.serve((input, output))
		.await
		.map_err(|_| ServeError::Transport)?;
	running.waiting().await.map_err(|_| ServeError::Transport)?;
	Ok(())
}

#[cfg(test)]
mod tests {
	use std::time::Duration;

	use serde_json::{Value, json};
	use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, duplex};

	use super::{ServerOptions, serve};

	fn options() -> ServerOptions {
		ServerOptions {
			data_dir: "data".into(),
			offline: true,
			allow_mutating: false,
			allow_destructive: false,
		}
	}

	#[test]
	fn the_stub_completes_the_initialize_handshake_over_memory_streams() {
		let runtime = tokio::runtime::Builder::new_current_thread()
			.enable_time()
			.build()
			.unwrap_or_else(|e| panic!("runtime: {e}"));
		runtime.block_on(async {
			let (client_write, server_read) = duplex(64 * 1024);
			let (server_write, client_read) = duplex(64 * 1024);
			let server = tokio::spawn(serve(options(), server_read, server_write));
			let mut to_server = client_write;
			let mut from_server = BufReader::new(client_read);
			let request = json!({
				"jsonrpc": "2.0",
				"id": 1,
				"method": "initialize",
				"params": {
					"protocolVersion": "2025-06-18",
					"capabilities": {},
					"clientInfo": { "name": "test-client", "version": "0" }
				}
			});
			to_server
				.write_all(format!("{request}\n").as_bytes())
				.await
				.unwrap_or_else(|e| panic!("write: {e}"));
			let mut line = String::new();
			tokio::time::timeout(Duration::from_secs(10), from_server.read_line(&mut line))
				.await
				.unwrap_or_else(|_| panic!("no answer in 10 s"))
				.unwrap_or_else(|e| panic!("read: {e}"));
			let answer: Value = serde_json::from_str(&line)
				.unwrap_or_else(|e| panic!("answer is not JSON ({e}): {line:?}"));
			assert_eq!(answer["id"], 1, "{answer}");
			assert_eq!(
				answer["result"]["protocolVersion"], "2025-06-18",
				"{answer}"
			);
			assert_eq!(
				answer["result"]["serverInfo"]["name"], "reforgeon-mcp",
				"{answer}"
			);
			to_server
				.write_all(b"{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n")
				.await
				.unwrap_or_else(|e| panic!("write: {e}"));
			drop(to_server);
			let ended = tokio::time::timeout(Duration::from_secs(10), server)
				.await
				.unwrap_or_else(|_| panic!("the server did not stop when the input closed"))
				.unwrap_or_else(|e| panic!("join: {e}"));
			assert_eq!(ended, Ok(()));
		});
	}
}
