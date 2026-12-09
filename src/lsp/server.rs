use crate::config::FalconConfig;
use crate::lsp::actions::generate_code_actions;
use crate::lsp::diagnostics::{analyze_source, issues_to_diagnostics_with_source};
use crate::rules::RuleRegistry;
use dashmap::DashMap;
use serde_json::Value;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tower_lsp::jsonrpc::Result;
use tower_lsp::lsp_types::*;
use tower_lsp::{Client, LanguageServer};

/// Server-side command ids advertised in `executeCommandProvider`.
///
/// `vscode-languageclient` registers an editor command for every advertised
/// id, so these must not collide with commands an extension contributes
/// itself. Hence the `server.` namespace.
pub const CMD_FIX_ALL: &str = "falcon.server.fixAll";
pub const CMD_ANALYZE: &str = "falcon.server.analyze";

/// Command ids from falcon-lsp 0.7.0 and earlier, still accepted so older
/// clients keep working.
const LEGACY_CMD_FIX_ALL: &str = "falcon.fixAll";
const LEGACY_CMD_ANALYZE: &str = "falcon.analyze";

/// The longest a changed document waits before it is analysed. Editors send
/// the whole document on every keystroke; analysing each one of a burst
/// wastes work and delays the result that matters, the last.
const MAX_DEBOUNCE: Duration = Duration::from_millis(150);

/// How long to wait after an edit: as long as the document's last analysis
/// took. A cheap file is analysed at once; an expensive one waits long
/// enough for a burst of keystrokes to collapse into one analysis.
fn debounce_for(last_analysis: Option<Duration>) -> Duration {
    last_analysis.unwrap_or(Duration::ZERO).min(MAX_DEBOUNCE)
}

pub struct FalconLspServer {
    pub client: Client,
    state: Arc<State>,
}

/// Shared with the debounced analysis tasks.
struct State {
    config: tokio::sync::RwLock<(FalconConfig, Arc<RuleRegistry>)>,
    documents: DashMap<Url, String>,
    diagnostics_cache: DashMap<Url, Vec<Diagnostic>>,
    /// Bumped on every edit; an analysis publishes only if its generation
    /// is still the latest, so a superseded result is never shown.
    generations: DashMap<Url, u64>,
    /// How long each document's last analysis took.
    costs: DashMap<Url, Duration>,
    /// Latest LSP document version seen per open document; a `didChange`
    /// older than it arrived late and is ignored.
    versions: DashMap<Url, i32>,
}

fn registry_for(config: &FalconConfig) -> Arc<RuleRegistry> {
    let mut registry = RuleRegistry::new();
    registry.register_defaults(config);
    Arc::new(registry)
}

impl FalconLspServer {
    pub fn new(client: Client) -> Self {
        let config = FalconConfig::default();
        let registry = registry_for(&config);
        Self {
            client,
            state: Arc::new(State {
                config: tokio::sync::RwLock::new((config, registry)),
                documents: DashMap::new(),
                diagnostics_cache: DashMap::new(),
                generations: DashMap::new(),
                costs: DashMap::new(),
                versions: DashMap::new(),
            }),
        }
    }

    /// Record a new version of `uri` and return its generation.
    fn bump(&self, uri: &Url) -> u64 {
        let mut entry = self.state.generations.entry(uri.clone()).or_insert(0);
        *entry += 1;
        *entry
    }

    /// Analyse now (open, save, explicit requests).
    async fn analyze_and_publish(&self, uri: &Url, source: &str) {
        let generation = self.bump(uri);
        analyze(
            self.client.clone(),
            Arc::clone(&self.state),
            uri.clone(),
            source.to_string(),
            generation,
        )
        .await;
    }

    /// Analyse once typing pauses (see [`debounce_for`]).
    fn analyze_debounced(&self, uri: Url, source: String) {
        let generation = self.bump(&uri);
        let wait = debounce_for(self.state.costs.get(&uri).map(|c| *c));
        let client = self.client.clone();
        let state = Arc::clone(&self.state);
        tokio::spawn(async move {
            tokio::time::sleep(wait).await;
            analyze(client, state, uri, source, generation).await;
        });
    }

    /// Analyse `source` without publishing, for requests that need
    /// diagnostics matching the current text (cached ones may describe an
    /// older version while a change waits out its debounce).
    async fn compute_diagnostics(&self, uri: &Url, source: &str) -> Vec<Diagnostic> {
        let (config, registry) = self.state.config.read().await.clone();
        let file_path = uri_to_path(uri);
        let source = source.to_string();
        tokio::task::spawn_blocking(move || {
            let issues = analyze_source(&source, &file_path, &config, &registry);
            issues_to_diagnostics_with_source(&issues, &source)
        })
        .await
        .unwrap_or_default()
    }

    async fn try_load_config(&self, workspace_path: &std::path::Path) {
        if let Ok(config) = FalconConfig::load(workspace_path) {
            let registry = registry_for(&config);
            *self.state.config.write().await = (config, registry);
        }
    }
}

fn is_current(state: &State, uri: &Url, generation: u64) -> bool {
    state.generations.get(uri).is_some_and(|g| *g == generation)
}

/// Analyse `source` off the async workers and publish the diagnostics,
/// unless a newer version of the document arrived in the meantime.
async fn analyze(client: Client, state: Arc<State>, uri: Url, source: String, generation: u64) {
    if !is_current(&state, &uri, generation) {
        return;
    }
    let (config, registry) = state.config.read().await.clone();
    let file_path = uri_to_path(&uri);
    let started = std::time::Instant::now();
    let analysed = tokio::task::spawn_blocking(move || {
        let issues = analyze_source(&source, &file_path, &config, &registry);
        issues_to_diagnostics_with_source(&issues, &source)
    })
    .await;
    state.costs.insert(uri.clone(), started.elapsed());
    let Ok(diagnostics) = analysed else { return };
    if !is_current(&state, &uri, generation) {
        return;
    }
    state
        .diagnostics_cache
        .insert(uri.clone(), diagnostics.clone());
    client.publish_diagnostics(uri, diagnostics, None).await;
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
        // After shutdown the only valid message is `exit`, but tower-lsp only
        // stops serving when stdin closes, so a client that sends `exit` and
        // waits would wait forever. Exit shortly after answering instead.
        tokio::spawn(async {
            tokio::time::sleep(Duration::from_millis(500)).await;
            std::process::exit(0);
        });
        Ok(())
    }

    async fn did_open(&self, params: DidOpenTextDocumentParams) {
        let uri = params.text_document.uri;
        let source = params.text_document.text;

        if !uri.as_str().ends_with(".dart") {
            return;
        }

        self.state.documents.insert(uri.clone(), source.clone());
        self.state
            .versions
            .insert(uri.clone(), params.text_document.version);
        self.analyze_and_publish(&uri, &source).await;
    }

    async fn did_change(&self, params: DidChangeTextDocumentParams) {
        let uri = params.text_document.uri;
        let version = params.text_document.version;

        if !uri.as_str().ends_with(".dart") {
            return;
        }
        // Ignore a change that arrives after a newer one.
        if self.state.versions.get(&uri).is_some_and(|v| *v > version) {
            return;
        }

        if let Some(change) = params.content_changes.into_iter().last() {
            self.state.versions.insert(uri.clone(), version);
            self.state
                .documents
                .insert(uri.clone(), change.text.clone());
            self.analyze_debounced(uri, change.text);
        }
    }

    async fn did_save(&self, params: DidSaveTextDocumentParams) {
        let uri = params.text_document.uri;

        if !uri.as_str().ends_with(".dart") {
            return;
        }

        if let Some(source) = params.text {
            self.state.documents.insert(uri.clone(), source.clone());
            self.analyze_and_publish(&uri, &source).await;
        } else if let Some(source) = self.state.documents.get(&uri) {
            let source = source.clone();
            self.analyze_and_publish(&uri, &source).await;
        }
    }

    async fn did_close(&self, params: DidCloseTextDocumentParams) {
        let uri = params.text_document.uri;
        self.state.documents.remove(&uri);
        self.state.diagnostics_cache.remove(&uri);
        self.state.generations.remove(&uri);
        self.state.costs.remove(&uri);
        self.state.versions.remove(&uri);
        self.client.publish_diagnostics(uri, Vec::new(), None).await;
    }

    async fn code_action(&self, params: CodeActionParams) -> Result<Option<CodeActionResponse>> {
        let uri = &params.text_document.uri;

        let source = match self.state.documents.get(uri) {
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
                for (uri, source) in self.open_documents() {
                    self.analyze_and_publish(&uri, &source).await;
                }
                self.client
                    .log_message(MessageType::INFO, "Falcon: Re-analyzed all open files")
                    .await;
            }
            CMD_FIX_ALL | LEGACY_CMD_FIX_ALL => {
                let documents = self.open_documents();
                let mut changes = std::collections::HashMap::new();
                for (uri, source) in documents {
                    // Analyse the current text rather than reading the cache:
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

        for (uri, source) in self.open_documents() {
            self.analyze_and_publish(&uri, &source).await;
        }
    }
}

impl FalconLspServer {
    /// A snapshot of the open documents, so no map lock is held across awaits.
    fn open_documents(&self) -> Vec<(Url, String)> {
        self.state
            .documents
            .iter()
            .map(|e| (e.key().clone(), e.value().clone()))
            .collect()
    }
}

fn uri_to_path(uri: &Url) -> PathBuf {
    uri.to_file_path()
        .unwrap_or_else(|_| PathBuf::from(uri.path()))
}

fn uri_to_path_opt(uri: &Url) -> Option<PathBuf> {
    uri.to_file_path().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debounce_follows_the_last_analysis_cost_up_to_a_cap() {
        assert_eq!(debounce_for(None), Duration::ZERO);
        assert_eq!(
            debounce_for(Some(Duration::from_millis(12))),
            Duration::from_millis(12)
        );
        assert_eq!(debounce_for(Some(Duration::from_secs(2))), MAX_DEBOUNCE);
    }
}
