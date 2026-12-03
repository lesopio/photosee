use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PluginKind {
    Classifier,
    Importer,
    Exporter,
    EditorFilter,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PluginRuntime {
    Builtin,
    StdioJsonRpc,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigField {
    pub key: String,
    pub label: String,
    pub field_type: String, // "boolean" | "number" | "string"
    pub default_value: serde_json::Value,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginManifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub author: String,
    pub description: String,
    pub kind: PluginKind,
    pub runtime: PluginRuntime,
    pub entry: Option<String>,
    pub capabilities: Vec<String>,
    #[serde(default)]
    pub config_schema: Vec<ConfigField>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledPluginInfo {
    pub manifest: PluginManifest,
    pub enabled: bool,
    pub is_builtin: bool,
    pub install_dir: String,
    pub config: serde_json::Value,
    pub installed_at: i64,
    pub last_run_at: Option<i64>,
}

/// Offline marketplace catalog placeholder entry (for reserved plugin ecosystem & local package install).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MarketplaceCatalogItem {
    pub id: String,
    pub name: String,
    pub version: String,
    pub author: String,
    pub description: String,
    pub kind: PluginKind,
    pub capabilities: Vec<String>,
    pub status: String, // "installed" | "offline-slot"
    pub protocol_hint: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClassificationRunResult {
    pub plugin_id: String,
    pub processed: usize,
    pub tagged: usize,
    pub duration_ms: u64,
}
