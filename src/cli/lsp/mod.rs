// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

//! Single-writer session. Analyze configuration files without running data loading or exports.
#![expect(
    clippy::mutable_key_type,
    reason = "lsp_types::Uri equality, order and hash use only its immutable string, never the lazy authority cache"
)]
mod check;
mod data;
pub(super) use check::check_project;
pub(super) use data::index_data;
mod document;
mod format;
pub(super) use format::format_file;
mod hints;
mod members;
mod symbols;
mod workspace;

use document::Document;
use lsp_server::{Message, Notification, Request, Response};
use lsp_types::{
    DidChangeTextDocumentParams, DidCloseTextDocumentParams, DidOpenTextDocumentParams,
    TextDocumentPositionParams, Uri,
};
use serde_json::{Value, json};
use std::{collections::HashMap, io};

#[derive(Default, PartialEq)]
enum Phase {
    #[default]
    Starting,
    Ready,
    Shutdown,
}

#[derive(Default)]
struct Session {
    phase: Phase,
    prepared: Option<workspace::Prepared>,
    registrations: Vec<Value>,
    refresh_sequence: Option<u64>,
    workspace: workspace::Workspace,
    published: HashMap<Uri, (i32, Vec<Value>)>,
    documents: HashMap<Uri, Document>,
}

pub(super) fn run() -> anyhow::Result<bool> {
    let mut session = Session::default();
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    while let Some(message) = Message::read(&mut input)? {
        match message {
            Message::Request(req) => Message::Response(session.request(req)).write(&mut output)?,
            Message::Notification(n) if n.method == "exit" => {
                return Ok(session.phase == Phase::Shutdown);
            }
            Message::Notification(n)
                if session.phase == Phase::Ready
                    && n.method == "initialized"
                    && !session.registrations.is_empty() =>
            {
                let registrations = std::mem::take(&mut session.registrations);
                Message::Request(Request::new(
                    "configforge-cfs".to_owned().into(),
                    "client/registerCapability".into(),
                    json!({"registrations":registrations}),
                ))
                .write(&mut output)?;
            }
            Message::Notification(n) if session.phase == Phase::Ready => {
                for reply in session.notify(n).unwrap_or_default() {
                    reply.write(&mut output)?;
                }
            }
            _ => {}
        }
    }
    Ok(session.phase == Phase::Shutdown)
}

impl Session {
    fn request(&mut self, req: Request) -> Response {
        let id = req.id;
        let method = req.method.as_str();
        if self.phase == Phase::Starting {
            if method != "initialize" {
                return Response::new_err(id, -32002, "Server not initialized".into());
            }
            let options = &req.params["initializationOptions"];
            if let Some(version) = options.get("configforgeEditorProtocol")
                && version != 1
            {
                return Response::new_err(id, -32602, "Incompatible ConfigForge editor protocol. Update the CLI and extension together.".into());
            }
            if options["watchProjectFiles"] == true
                && req.params["capabilities"]["workspace"]["didChangeWatchedFiles"]["dynamicRegistration"]
                    == true
            {
                self.registrations.push(json!({
                    "id":"configforge-files",
                    "method":"workspace/didChangeWatchedFiles",
                    "registerOptions":{"watchers":(["cfs","toml","yaml","yml"]).map(|ext| json!({"globPattern":format!("**/*.{ext}")}))}
                }));
            }
            self.workspace.initialize(&req.params);
            self.phase = Phase::Ready;
            if req.params["capabilities"]["workspace"]["semanticTokens"]["refreshSupport"] == true {
                self.refresh_sequence = Some(0);
            }
            let mut caps = json!({
                "experimental":{"configforgeDataRename":1},
                "positionEncoding":"utf-16",
                "textDocumentSync":{"openClose":true,"change":2},
                "completionProvider":{"triggerCharacters":[":","<","@","=","(",",","[",".","\"","'"]},
                "signatureHelpProvider":{"triggerCharacters":["(",","]},
                "definitionProvider":true,"referencesProvider":true,
                "hoverProvider":true,"documentSymbolProvider":true,
                "renameProvider":{"prepareProvider":true},
                "codeActionProvider":{"codeActionKinds":["quickfix"]}
            });
            let client = &req.params["capabilities"]["textDocument"];
            let tokens = json!({"legend":{"tokenTypes":workspace::TOKEN_TYPES,"tokenModifiers":["declaration"]},"full":true});
            // Formatting is CFS-only. Semantic results require an indexed document.
            for (feature, method, provider, mut options) in [
                (
                    "formatting",
                    "textDocument/formatting",
                    "documentFormattingProvider",
                    json!({}),
                ),
                (
                    "semanticTokens",
                    "textDocument/semanticTokens",
                    "semanticTokensProvider",
                    tokens,
                ),
            ] {
                if client[feature]["dynamicRegistration"] == true {
                    options["documentSelector"] = if feature == "semanticTokens" {
                        json!([{"language":"configforge-cfs"},{"scheme":"file","pattern":"**/*.{toml,yaml,yml}"}])
                    } else {
                        json!([{"language":"configforge-cfs"}])
                    };
                    self.registrations.push(json!({"id":format!("configforge-{feature}"),"method":method,"registerOptions":options}));
                } else {
                    caps[provider] = options;
                }
            }
            return Response::new_ok(
                id,
                json!({
                    "serverInfo":{"name":"ConfigForge","version":env!("CARGO_PKG_VERSION")},
                    "capabilities":caps
                }),
            );
        }
        if self.phase == Phase::Shutdown || method == "initialize" {
            return Response::new_err(id, -32600, "Invalid lifecycle request".into());
        }
        if method == "shutdown" {
            self.phase = Phase::Shutdown;
            return Response::new_ok(id, Value::Null);
        }
        if matches!(
            method,
            "configforge/planDataRename" | "configforge/dataRenameKey"
        ) {
            let result = if method == "configforge/planDataRename" {
                data::rename::plan(req.params)
            } else {
                data::rename::replacement(req.params)
            };
            return match result {
                Ok(plan) => Response::new_ok(id, plan),
                Err(reason) => Response::new_err(id, -32803, reason.into()),
            };
        }
        let include = req.params["context"]["includeDeclaration"]
            .as_bool()
            .unwrap_or(false);
        let result = match method {
            "textDocument/prepareRename" | "textDocument/rename" => {
                let Ok(p) =
                    serde_json::from_value::<TextDocumentPositionParams>(req.params.clone())
                else {
                    return Response::new_err(id, -32602, "Expected a symbol position".into());
                };
                let uri = &p.text_document.uri;
                if method == "textDocument/prepareRename" {
                    self.prepared = self.workspace.prepare(uri, p.position, &self.documents);
                    Some(self.prepared.as_ref().map_or(
                        Value::Null,
                        |t| json!({"range":t.range,"placeholder":t.name}),
                    ))
                } else {
                    let Some(name) = req.params["newName"].as_str() else {
                        return Response::new_err(id, -32602, "Expected newName".into());
                    };
                    let prior = self.prepared.take();
                    match self.workspace.rename(
                        uri,
                        p.position,
                        name,
                        &self.documents,
                        prior.as_ref(),
                    ) {
                        Ok(edit) => Some(edit),
                        Err(reason) => return Response::new_err(id, -32803, reason.into()),
                    }
                }
            }
            "textDocument/formatting" => {
                serde_json::from_value::<lsp_types::DocumentFormattingParams>(req.params)
                    .ok()
                    .map(|p| match self.documents.get(&p.text_document.uri) {
                        Some(d) if d.cfs => json!(format::edits(&d.text, &p.options)),
                        _ => Value::Null,
                    })
            }
            "textDocument/semanticTokens/full" => {
                serde_json::from_value::<lsp_types::SemanticTokensParams>(req.params)
                    .ok()
                    .map(|p| {
                        let u = &p.text_document.uri;
                        if self.documents.contains_key(u) {
                            self.workspace.semantic(u)
                        } else {
                            Value::Null
                        }
                    })
            }
            "textDocument/codeAction" => {
                serde_json::from_value::<lsp_types::CodeActionParams>(req.params)
                    .ok()
                    .map(|p| {
                        let u = &p.text_document.uri;
                        if p.context.only.is_some_and(|kinds| {
                            !kinds.contains(&lsp_types::CodeActionKind::QUICKFIX)
                        }) {
                            return json!([]);
                        }
                        self.documents
                            .get(u)
                            .map_or(Value::Null, |doc| self.workspace.fixes(u, doc, p.range))
                    })
            }
            "textDocument/documentSymbol" => {
                serde_json::from_value::<lsp_types::DocumentSymbolParams>(req.params)
                    .ok()
                    .map(|p| {
                        let uri = &p.text_document.uri;
                        match (self.documents.get(uri), self.workspace.get(uri)) {
                            (Some(d), _) if d.cfs => d.symbols.clone(),
                            (_, Some(m)) => m.symbols(),
                            _ => Value::Null,
                        }
                    })
            }
            "textDocument/completion"
            | "textDocument/signatureHelp"
            | "textDocument/definition"
            | "textDocument/hover"
            | "textDocument/references" => {
                serde_json::from_value::<TextDocumentPositionParams>(req.params)
                    .ok()
                    .and_then(|p| {
                        let uri = &p.text_document.uri;
                        let doc = self.documents.get(uri)?;
                        if self.workspace.get(uri).is_none() {
                            return Some(Value::Null);
                        }
                        let offset = doc.offset(p.position)?;
                        Some(match method {
                            "textDocument/completion" => {
                                self.workspace.completion(uri, doc, offset)
                            }
                            "textDocument/signatureHelp" if doc.cfs => {
                                hints::signature(&doc.text[..offset])
                            }
                            "textDocument/signatureHelp" => Value::Null,
                            _ => self
                                .workspace
                                .navigation(method, uri, p.position, include)
                                .unwrap_or(Value::Null),
                        })
                    })
            }
            _ => return Response::new_err(id, -32601, format!("Unsupported method {method}")),
        };
        match result {
            Some(v) => Response::new_ok(id, v),
            None => Response::new_err(id, -32602, "Invalid document or position".into()),
        }
    }

    fn notify(&mut self, n: Notification) -> serde_json::Result<Vec<Message>> {
        let mut refresh = true;
        match n.method.as_str() {
            "textDocument/didOpen" => {
                let p =
                    serde_json::from_value::<DidOpenTextDocumentParams>(n.params)?.text_document;
                let cfs = matches!(p.language_id.as_str(), "configforge-cfs" | "cfs");
                if !cfs && !workspace::path(&p.uri).is_some_and(|p| symbols::frontend(&p).is_some())
                {
                    return Ok(vec![]);
                }
                self.workspace.invalidate(&p.uri);
                self.documents
                    .insert(p.uri, Document::new(p.text, p.version, cfs));
            }
            "textDocument/didChange" => {
                let p: DidChangeTextDocumentParams = serde_json::from_value(n.params)?;
                let uri = p.text_document.uri;
                let Some(doc) = self.documents.get_mut(&uri) else {
                    return Ok(vec![]);
                };
                let Some(next) = doc.changed(p.text_document.version, p.content_changes) else {
                    return Ok(vec![]);
                };
                *doc = next;
                refresh = self.workspace.edit(&uri, doc);
            }
            "textDocument/didClose" => {
                let uri = serde_json::from_value::<DidCloseTextDocumentParams>(n.params)?
                    .text_document
                    .uri;
                self.documents.remove(&uri);
                self.workspace.invalidate(&uri);
            }
            "workspace/didChangeWatchedFiles" => {
                let p: lsp_types::DidChangeWatchedFilesParams = serde_json::from_value(n.params)?;
                for change in p.changes {
                    self.workspace.watched(&change.uri, &self.documents);
                }
            }
            _ => return Ok(vec![]),
        }
        if refresh {
            self.workspace.refresh(&self.documents);
        }
        let mut replies = Vec::new();
        let affected = self.workspace.affected();
        self.published.retain(|u, _| {
            let keep = self.documents.contains_key(u) && self.workspace.get(u).is_some();
            if !keep {
                replies.push(publish(u.clone(), None, vec![]));
            }
            keep
        });
        let mut refresh_tokens = false;
        for uri in affected {
            if let Some(doc) = self.documents.get(&uri)
                && self.workspace.get(&uri).is_some()
            {
                // An unchanged open document can acquire different bindings
                // when an imported file changes, without any local edit event.
                refresh_tokens |= self
                    .published
                    .get(&uri)
                    .is_some_and(|(v, _)| *v == doc.version);
                let current = (doc.version, self.workspace.diagnostics(&uri));
                if self.published.get(&uri) != Some(&current) {
                    replies.push(publish(uri.clone(), Some(doc.version), current.1.clone()));
                    self.published.insert(uri, current);
                }
            }
        }
        if refresh_tokens && let Some(seq) = &mut self.refresh_sequence {
            *seq += 1;
            replies.push(Message::Request(Request::new(
                format!("refresh-{seq}").into(),
                "workspace/semanticTokens/refresh".into(),
                Value::Null,
            )));
        }
        Ok(replies)
    }
}

fn publish(uri: Uri, version: Option<i32>, diagnostics: Vec<Value>) -> Message {
    Notification::new(
        "textDocument/publishDiagnostics".into(),
        json!({
            "uri":uri,"version":version,"diagnostics":diagnostics
        }),
    )
    .into()
}
