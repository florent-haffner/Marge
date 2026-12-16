//! MCP server: lets an AI assistant (Claude Code, Claude Desktop…) look at
//! the disk through Marge, started as `Marge --mcp`.
//!
//! The transport is stdio: one JSON-RPC 2.0 message per line on standard
//! input, one answer per line on standard output, logs on standard error. The
//! protocol part needed here (`initialize`, `ping`, `tools/list`,
//! `tools/call`) is small enough to be written on `serde_json` rather than
//! pulling an SDK and an async runtime into the executable.
//!
//! Every tool reads: none deletes, moves or edits anything. Deleting stays in
//! the interface, behind its confirmation. The tools themselves are in
//! `tools`, and only call the core ([`crate::analysis`], [`crate::cleaning`],
//! [`crate::models`], [`crate::system`]).

mod tools;

use std::io::{BufRead, Write};

use serde_json::{Value, json};

/// Protocol versions understood, newest first.
const VERSIONS: &[&str] = &["2025-06-18", "2025-03-26", "2024-11-05"];

const INSTRUCTIONS: &str = "Marge analyses disk usage on this computer. Its tools only read: \
they measure the disk, a folder, the caches that can be emptied and the local AI models, and \
list suggestions. Nothing is deleted from here: to free space, tell the user what to remove \
and let them do it in Marge's window, which asks for confirmation.";

/// Serves requests read from `input` until it closes.
pub fn serve(input: impl BufRead, mut output: impl Write) -> std::io::Result<()> {
    for line in input.lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let answer = match serde_json::from_str::<Value>(&line) {
            Ok(msg) => handle(&msg),
            Err(e) => Some(error(Value::Null, -32700, &format!("parse error: {e}"))),
        };
        if let Some(a) = answer {
            writeln!(output, "{a}")?;
            output.flush()?;
        }
    }
    Ok(())
}

/// Runs the server on the process's standard input and output.
pub fn run() -> std::io::Result<()> {
    let stdin = std::io::stdin();
    serve(stdin.lock(), std::io::stdout().lock())
}

/// The answer to one message, `None` for a notification.
pub fn handle(msg: &Value) -> Option<Value> {
    let method = msg.get("method").and_then(Value::as_str);
    let Some(id) = msg.get("id").cloned() else {
        // Notifications (`notifications/initialized`, cancellations) need no answer.
        return None;
    };
    let Some(method) = method else {
        return Some(error(id, -32600, "invalid request"));
    };
    let params = msg.get("params").cloned().unwrap_or(Value::Null);
    let result = match method {
        "initialize" => initialize(&params),
        "ping" => json!({}),
        "tools/list" => json!({ "tools": tools::list() }),
        "tools/call" => {
            let Some(name) = params.get("name").and_then(Value::as_str) else {
                return Some(error(id, -32602, "missing tool name"));
            };
            let args = params.get("arguments").cloned().unwrap_or(json!({}));
            match tools::call(name, &args) {
                None => return Some(error(id, -32602, &format!("unknown tool: {name}"))),
                Some(Ok(value)) => json!({
                    "content": [{ "type": "text", "text": pretty(&value) }],
                    "isError": false,
                }),
                Some(Err(message)) => json!({
                    "content": [{ "type": "text", "text": message }],
                    "isError": true,
                }),
            }
        }
        _ => return Some(error(id, -32601, &format!("method not found: {method}"))),
    };
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

fn initialize(params: &Value) -> Value {
    let asked = params.get("protocolVersion").and_then(Value::as_str);
    let version = asked
        .filter(|v| VERSIONS.contains(v))
        .unwrap_or(VERSIONS[0]);
    json!({
        "protocolVersion": version,
        "capabilities": { "tools": {} },
        "serverInfo": {
            "name": "marge",
            "title": "Marge",
            "version": env!("CARGO_PKG_VERSION"),
        },
        "instructions": INSTRUCTIONS,
    })
}

fn error(id: Value, code: i64, message: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": { "code": code, "message": message },
    })
}

fn pretty(v: &Value) -> String {
    serde_json::to_string_pretty(v).unwrap_or_else(|_| v.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(method: &str, params: Value) -> Value {
        handle(&json!({"jsonrpc": "2.0", "id": 7, "method": method, "params": params})).unwrap()
    }

    #[test]
    fn initialize_agrees_on_a_version() {
        let r = ask("initialize", json!({"protocolVersion": "2025-03-26"}));
        assert_eq!(r["id"], 7);
        assert_eq!(r["result"]["protocolVersion"], "2025-03-26");
        assert_eq!(r["result"]["serverInfo"]["name"], "marge");
        assert!(r["result"]["capabilities"]["tools"].is_object());
        let r = ask("initialize", json!({"protocolVersion": "1999-01-01"}));
        assert_eq!(r["result"]["protocolVersion"], VERSIONS[0]);
    }

    #[test]
    fn notifications_get_no_answer() {
        assert!(
            handle(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"})).is_none()
        );
    }

    #[test]
    fn unknown_methods_and_tools_are_errors() {
        assert_eq!(ask("resources/list", json!({}))["error"]["code"], -32601);
        assert_eq!(
            ask("tools/call", json!({"name": "delete_everything"}))["error"]["code"],
            -32602
        );
        assert_eq!(ask("tools/call", json!({}))["error"]["code"], -32602);
    }

    #[test]
    fn every_tool_reads_only() {
        let r = ask("tools/list", json!({}));
        let tools = r["result"]["tools"].as_array().unwrap();
        let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
        assert_eq!(
            names,
            [
                "disk_overview",
                "analyze_folder",
                "suggestions",
                "cleanup_preview",
                "local_models"
            ]
        );
        for t in tools {
            assert_eq!(t["annotations"]["readOnlyHint"], true, "{}", t["name"]);
            assert_eq!(t["annotations"]["destructiveHint"], false);
            assert_eq!(t["inputSchema"]["type"], "object");
        }
    }

    #[test]
    fn serves_line_by_line() {
        let input = concat!(
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#,
            "\n",
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
            "\n\nnot json\n",
            r#"{"jsonrpc":"2.0","id":2,"method":"ping"}"#,
            "\n"
        );
        let mut out = Vec::new();
        serve(input.as_bytes(), &mut out).unwrap();
        let lines: Vec<Value> = String::from_utf8(out)
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0]["id"], 1);
        assert_eq!(lines[1]["error"]["code"], -32700);
        assert_eq!(lines[2]["result"], json!({}));
    }

    #[test]
    fn analyze_folder_reports_a_folder() {
        let dir = crate::system::fs::test_dir();
        std::fs::create_dir_all(dir.path().join("a")).unwrap();
        std::fs::write(dir.path().join("a/big.bin"), vec![0u8; 50_000]).unwrap();
        std::fs::write(dir.path().join("small.txt"), b"hello").unwrap();
        let r = ask(
            "tools/call",
            json!({"name": "analyze_folder", "arguments": {"path": dir.path(), "limit": 5}}),
        );
        assert_eq!(r["result"]["isError"], false);
        let text = r["result"]["content"][0]["text"].as_str().unwrap();
        let v: Value = serde_json::from_str(text).unwrap();
        assert_eq!(v["files"], 2);
        assert!(
            v["largest_files"][0]["path"]
                .as_str()
                .unwrap()
                .ends_with("big.bin")
        );
        assert!(
            v["largest_folders"][0]["path"]
                .as_str()
                .unwrap()
                .ends_with("a")
        );
        // Nothing was touched.
        assert!(dir.path().join("a/big.bin").exists());
    }

    #[test]
    fn analyze_folder_needs_a_folder() {
        let r = ask(
            "tools/call",
            json!({"name": "analyze_folder", "arguments": {"path": "relative/folder"}}),
        );
        assert_eq!(r["result"]["isError"], true);
        let r = ask(
            "tools/call",
            json!({"name": "analyze_folder", "arguments": {"path": "/nonexistent/marge"}}),
        );
        assert_eq!(r["result"]["isError"], true);
    }
}
