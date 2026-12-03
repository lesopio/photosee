use crate::classifier::{ClassificationTag, ClassifierInput};
use crate::manifest::PluginManifest;
use anyhow::{anyhow, Context, Result};
use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Command, Stdio};

#[derive(Serialize)]
struct JsonRpcRequest<T: Serialize> {
    jsonrpc: &'static str,
    id: u64,
    method: &'static str,
    params: T,
}

#[derive(Deserialize)]
struct JsonRpcResponse<T> {
    result: Option<T>,
    error: Option<serde_json::Value>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BatchClassifyItemResult {
    id: i64,
    tags: Vec<ClassificationTag>,
}

/// Runs an external offline ML classifier plugin via newline-delimited Stdio JSON-RPC 2.0.
/// Any language (Rust, Python/PyTorch/CLIP, ONNX Runtime, C++) can implement this 1-endpoint contract.
pub fn run_external_classifier(
    manifest: &PluginManifest,
    install_dir: &Path,
    inputs: &[ClassifierInput],
    config: &serde_json::Value,
) -> Result<Vec<(i64, Vec<ClassificationTag>)>> {
    let entry = manifest
        .entry
        .as_deref()
        .ok_or_else(|| anyhow!("External plugin '{}' missing 'entry' field", manifest.id))?;
    let entry_path = install_dir.join(entry);
    if !entry_path.exists() {
        return Err(anyhow!(
            "Plugin entry executable not found: {}",
            entry_path.display()
        ));
    }

    let mut child = Command::new(&entry_path)
        .current_dir(install_dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .with_context(|| format!("Failed to spawn plugin '{}'", manifest.id))?;

    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| anyhow!("Failed to open plugin stdin"))?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| anyhow!("Failed to open plugin stdout"))?;
    let mut reader = BufReader::new(stdout);

    let req = JsonRpcRequest {
        jsonrpc: "2.0",
        id: 1,
        method: "classify_batch",
        params: serde_json::json!({
            "config": config,
            "items": inputs,
        }),
    };
    let line = serde_json::to_string(&req)?;
    writeln!(stdin, "{}", line)?;
    stdin.flush()?;
    drop(stdin);

    let mut resp_line = String::new();
    reader.read_line(&mut resp_line)?;
    let _ = child.wait();

    let parsed: JsonRpcResponse<Vec<BatchClassifyItemResult>> =
        serde_json::from_str(resp_line.trim()).context("Invalid JSON-RPC response from plugin")?;
    if let Some(err) = parsed.error {
        return Err(anyhow!("Plugin '{}' returned error: {}", manifest.id, err));
    }

    let items = parsed.result.unwrap_or_default();
    Ok(items.into_iter().map(|r| (r.id, r.tags)).collect())
}
