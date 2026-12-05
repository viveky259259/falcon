use crate::config::FalconConfig;
use crate::lsp::actions::generate_code_actions;
use crate::lsp::diagnostics::{analyze_source, issues_to_diagnostics_with_source};
use crate::rules::RuleRegistry;
use dashmap::DashMap;
use serde_json::Value;
use std::path::PathBuf;
use tower_lsp::jsonrpc::Result;
use tower_lsp::lsp_types::*;
use tower_lsp::{Client, LanguageServer};

/// Server-side command ids advertised in `executeCommandProvider`.
///
/// `vscode-languageclient` registers an editor command for every advertised
/// id, so these must not collide with commands an extension contributes
/// itself (the VS Code extension owns `falcon.fixAll`). Hence the `server.`
/// namespace.
pub const CMD_FIX_ALL: &str = "falcon.server.fixAll";
pub const CMD_ANALYZE: &str = "falcon.server.analyze";

/// Pre-0.7 command ids, still accepted so older clients keep working.
const LEGACY_CMD_FIX_ALL: &str = "falcon.fixAll";
const LEGACY_CMD_ANALYZE: &str = "falcon.analyze";

/// Quiet period after a `didChange` before analysis starts. A burst of
/// keystrokes collapses into one analysis of the final text.
pub const CHANGE_DEBOUNCE: std::time::Duration = std::time::Duration::from_millis(150);

pub struct FalconLspServer {
    pub client: Client,
    pub config: tokio::sync::RwLock<FalconConfig>,
    pub documents: DashMap<Url, String>,
    pub diagnostics_cache: DashMap<Url, Vec<Diagnostic>>,
    /// Latest LSP document version seen per open document; older
    /// `didChange` notifications that arrive late are ignored.
    versions: DashMap<Url, i32>,
    /// Bumped on every event that makes earlier analysis results outdated
    /// (open, change, save, close, re-analyze). A result is published only
    /// if its generation is still current when analysis finishes.
    generations: DashMap<Url, u64>,
}

impl FalconLspServer {
    pub fn new(client: Client) -> Self {
        Self {
            client,
            config: tokio::sync::RwLock::new(FalconConfig::default()),
            documents: DashMap::new(),
            diagnostics_cache: DashMap::new(),
            versions: DashMap::new(),
            generations: DashMap::new(),
        }
    }

    fn bump_generation(&self, uri: &Url) -> u64 {
        let mut entry = self.generations.entry(uri.clone()).or_insert(0);
        *entry += 1;
        *entry
    }

    fn is_current(&self, uri: &Url, generation: u64) -> bool {
        self.generations.get(uri).map(|g| *g) == Some(generation)
    }

    /// Analyze `source` off the async runtime so other requests (code
    /// actions, new changes) are served while a large file is analyzed.
    async fn compute_diagnostics(&self, uri: &Url, source: &str) -> Vec<Diagnostic> {
        let file_path = uri_to_path(uri);
        let config = self.config.read().await.clone();
        let source = source.to_string();
        tokio::task::spawn_blocking(move || {
            let mut registry = RuleRegistry::new();
            registry.register_defaults(&config);
            let issues = analyze_source(&source, &file_path, &config, &registry);
            issues_to_diagnostics_with_source(&issues, &source)
        })
        .await
        .unwrap_or_default()
    }

    /// Analyze now and publish, superseding any pending analysis.
    async fn analyze_and_publish(&self, uri: &Url, source: &str) {
        let generation = self.bump_generation(uri);
        self.publish_if_current(uri, source, generation).await;
    }

    async fn publish_if_current(&self, uri: &Url, source: &str, generation: u64) {
        let diagnostics = self.compute_diagnostics(uri, source).await;
        // A newer edit (or a close) arrived while analyzing: drop this result.
        if !self.is_current(uri, generation) {
            return;
        }
        self.diagnostics_cache
            .insert(uri.clone(), diagnostics.clone());
        self.client
            .publish_diagnostics(uri.clone(), diagnostics, None)
            .await;
    }

    async fn try_load_config(&self, workspace_path: &std::path::Path) {
        if let Ok(config) = FalconConfig::load(workspace_path) {
            let mut cfg = self.config.write().await;
            *cfg = config;
        }
    }
}

#[tower_lsp::async_trait]
impl LanguageServer for FalconLspServer {
    async fn initialize(&self, params: InitializeParams) -> Result<InitializeResult> {
        if let Some(root_uri) = params.root_uri {
            if let Some(path) = uri_to_path_opt(&root_uri) {
                self.try_load_config(&path).await;
            }
        }

        Ok(InitializeResult {
            capabilities: ServerCapabilities {
                text_document_sync: Some(TextDocumentSyncCapability::Options(
                    TextDocumentSyncOptions {
                        open_close: Some(true),
                        change: Some(TextDocumentSyncKind::FULL),
                        save: Some(TextDocumentSyncSaveOptions::SaveOptions(SaveOptions {
                            include_text: Some(true),
                        })),
                        ..Default::default()
                    },
                )),
                code_action_provider: Some(CodeActionProviderCapability::Options(
                    CodeActionOptions {
                        code_action_kinds: Some(vec![CodeActionKind::QUICKFIX]),
                        resolve_provider: Some(false),
                        ..Default::default()
                    },
                )),
                execute_command_provider: Some(ExecuteCommandOptions {
                    commands: vec![CMD_FIX_ALL.to_string(), CMD_ANALYZE.to_string()],
                    ..Default::default()
                }),
                ..Default::default()
            },
            server_info: Some(ServerInfo {
                name: "Falcon".to_string(),
                version: Some(env!("CARGO_PKG_VERSION").to_string()),
            }),
        })
    }

    async fn initialized(&self, _: InitializedParams) {
        self.client
            .log_message(
                MessageType::INFO,
                format!(
                    "Falcon LSP server v{} initialized",
                    env!("CARGO_PKG_VERSION")
                ),
            )
            .await;
    }

    async fn shutdown(&self) -> Result<()> {
        Ok(())
    }

    async fn did_open(&self, params: DidOpenTextDocumentParams) {
        let uri = params.text_document.uri;
        let source = params.text_document.text;

        if !uri.as_str().ends_with(".dart") {
            return;
        }

        self.documents.insert(uri.clone(), source.clone());
        self.versions
            .insert(uri.clone(), params.text_document.version);
        self.analyze_and_publish(&uri, &source).await;
    }

    async fn did_change(&self, params: DidChangeTextDocumentParams) {
        let uri = params.text_document.uri;
        let version = params.text_document.version;

        if !uri.as_str().ends_with(".dart") {
            return;
        }

        let Some(change) = params.content_changes.into_iter().last() else {
            return;
        };
        // Ignore a change that arrives after a newer one.
        if self.versions.get(&uri).is_some_and(|v| *v > version) {
            return;
        }
        self.versions.insert(uri.clone(), version);
        self.documents.insert(uri.clone(), change.text.clone());

        let generation = self.bump_generation(&uri);
        tokio::time::sleep(CHANGE_DEBOUNCE).await;
        if !self.is_current(&uri, generation) {
            return; // superseded by a later keystroke during the quiet period
        }
        self.publish_if_current(&uri, &change.text, generation)
            .await;
    }

    async fn did_save(&self, params: DidSaveTextDocumentParams) {
        let uri = params.text_document.uri;

        if !uri.as_str().ends_with(".dart") {
            return;
        }

        if let Some(source) = params.text {
            self.documents.insert(uri.clone(), source.clone());
            self.analyze_and_publish(&uri, &source).await;
        } else if let Some(source) = self.documents.get(&uri) {
            let source = source.clone();
            self.analyze_and_publish(&uri, &source).await;
        }
    }

    async fn did_close(&self, params: DidCloseTextDocumentParams) {
        let uri = params.text_document.uri;
        // Removing the generation makes any in-flight analysis stale, so it
        // cannot re-publish diagnostics for a closed file.
        self.generations.remove(&uri);
        self.versions.remove(&uri);
        self.documents.remove(&uri);
        self.diagnostics_cache.remove(&uri);
        self.client.publish_diagnostics(uri, Vec::new(), None).await;
    }

    async fn code_action(&self, params: CodeActionParams) -> Result<Option<CodeActionResponse>> {
        let uri = &params.text_document.uri;

        let source = match self.documents.get(uri) {
            Some(s) => s.clone(),
            None => return Ok(None),
        };

        let diagnostics_in_range: Vec<Diagnostic> = params
            .context
            .diagnostics
            .iter()
            .filter(|d| d.source.as_deref() == Some("falcon"))
            .cloned()
            .collect();

        if diagnostics_in_range.is_empty() {
            return Ok(None);
        }

        let actions = generate_code_actions(uri, &diagnostics_in_range, &source);

        Ok(Some(actions))
    }

    async fn execute_command(&self, params: ExecuteCommandParams) -> Result<Option<Value>> {
        match params.command.as_str() {
            CMD_ANALYZE | LEGACY_CMD_ANALYZE => {
                for entry in self.documents.iter() {
                    let uri = entry.key().clone();
                    let source = entry.value().clone();
                    self.analyze_and_publish(&uri, &source).await;
                }
                self.client
                    .log_message(MessageType::INFO, "Falcon: Re-analyzed all open files")
                    .await;
            }
            CMD_FIX_ALL | LEGACY_CMD_FIX_ALL => {
                let documents: Vec<_> = self
                    .documents
                    .iter()
                    .map(|entry| (entry.key().clone(), entry.value().clone()))
                    .collect();
                let mut changes = std::collections::HashMap::new();
                for (uri, source) in documents {
                    // Analyze the current text rather than reading the cache:
                    // during the debounce window cached ranges may describe
                    // an older version, and edits must match this text.
                    let diagnostics = self.compute_diagnostics(&uri, &source).await;
                    let edits = crate::lsp::actions::fix_all_edits(&source, &diagnostics);
                    if !edits.is_empty() {
                        changes.insert(uri, edits);
                    }
                }
                if !changes.is_empty() {
                    let response = self
                        .client
                        .apply_edit(WorkspaceEdit {
                            changes: Some(changes),
                            ..Default::default()
                        })
                        .await?;
                    if !response.applied {
                        return Err(tower_lsp::jsonrpc::Error::invalid_params(
                            response
                                .failure_reason
                                .unwrap_or_else(|| "Client declined Falcon fixes".into()),
                        ));
                    }
                }
            }
            _ => {}
        }
        Ok(None)
    }

    async fn did_change_configuration(&self, params: DidChangeConfigurationParams) {
        if let Some(settings) = params.settings.as_object() {
            if let Some(falcon_settings) = settings.get("falcon") {
                let auto_fix_on_save = falcon_settings
                    .get("autoFixOnSave")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);

                self.client
                    .log_message(
                        MessageType::INFO,
                        format!("Falcon: autoFixOnSave = {}", auto_fix_on_save),
                    )
                    .await;
            }
        }

        for entry in self.documents.iter() {
            let uri = entry.key().clone();
            let source = entry.value().clone();
            self.analyze_and_publish(&uri, &source).await;
        }
    }
}

fn uri_to_path(uri: &Url) -> PathBuf {
    uri.to_file_path()
        .unwrap_or_else(|_| PathBuf::from(uri.path()))
}

fn uri_to_path_opt(uri: &Url) -> Option<PathBuf> {
    uri.to_file_path().ok()
}
