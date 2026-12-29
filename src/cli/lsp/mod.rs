// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

//! Single-writer session. No project loading, source reads or exports.
mod document;
mod hints;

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
            Message::Notification(n) if session.phase == Phase::Ready => {
                if let Ok(Some(reply)) = session.notify(n) {
                    Message::Notification(reply).write(&mut output)?;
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
            self.phase = Phase::Ready;
            return Response::new_ok(
                id,
                json!({
                    "serverInfo":{"name":"ConfigForge","version":env!("CARGO_PKG_VERSION")},
                    "capabilities":{
                        "positionEncoding":"utf-16",
                        "textDocumentSync":{"openClose":true,"change":2},
                        "completionProvider":{"triggerCharacters":[":","@","="]},
                        "signatureHelpProvider":{"triggerCharacters":["(",","]},
                        "documentSymbolProvider":true
                    }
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
        let result = match method {
            "textDocument/completion" | "textDocument/signatureHelp" => {
                serde_json::from_value::<TextDocumentPositionParams>(req.params)
                    .ok()
                    .and_then(|p| {
                        let d = self.documents.get(&p.text_document.uri)?;
                        let prefix = &d.text[..d.offset(p.position)?];
                        Some(if method == "textDocument/completion" {
                            hints::complete(prefix, &d.names)
                        } else {
                            hints::signature(prefix)
                        })
                    })
            }
            "textDocument/documentSymbol" => {
                serde_json::from_value::<lsp_types::DocumentSymbolParams>(req.params)
                    .ok()
                    .and_then(|p| self.documents.get(&p.text_document.uri))
                    .map(|d| d.symbols.clone())
            }
            _ => return Response::new_err(id, -32601, format!("Unsupported method {method}")),
        };
        match result {
            Some(v) => Response::new_ok(id, v),
            None => Response::new_err(id, -32602, "Invalid document or position".into()),
        }
    }

    fn notify(&mut self, n: Notification) -> serde_json::Result<Option<Notification>> {
        let (uri, doc) = match n.method.as_str() {
            "textDocument/didOpen" => {
                let p =
                    serde_json::from_value::<DidOpenTextDocumentParams>(n.params)?.text_document;
                if p.language_id != "configforge-cfs" && p.language_id != "cfs" {
                    return Ok(None);
                }
                (p.uri, Document::new(p.text, p.version))
            }
            "textDocument/didChange" => {
                let p: DidChangeTextDocumentParams = serde_json::from_value(n.params)?;
                let uri = p.text_document.uri;
                let Some(d) = self.documents.get(&uri) else {
                    return Ok(None);
                };
                let Some(next) = d.changed(p.text_document.version, p.content_changes) else {
                    return Ok(None);
                };
                (uri, next)
            }
            "textDocument/didClose" => {
                let uri = serde_json::from_value::<DidCloseTextDocumentParams>(n.params)?
                    .text_document
                    .uri;
                if self.documents.remove(&uri).is_none() {
                    return Ok(None);
                }
                return Ok(Some(publish(uri, None, vec![])));
            }
            _ => return Ok(None),
        };
        let reply = publish(uri.clone(), Some(doc.version), doc.diagnostics());
        self.documents.insert(uri, doc);
        Ok(Some(reply))
    }
}

fn publish(uri: Uri, version: Option<i32>, diagnostics: Vec<Value>) -> Notification {
    Notification::new(
        "textDocument/publishDiagnostics".into(),
        json!({
            "uri":uri,"version":version,"diagnostics":diagnostics
        }),
    )
}
