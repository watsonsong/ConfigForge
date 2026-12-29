// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use assert_cmd::Command;
use lsp_server::Message;
use serde_json::{Value, json};

const URI: &str = "file:///unsaved.cfs";

fn session(messages: Vec<Value>) -> Vec<Value> {
    let mut input = String::new();
    for mut message in messages {
        message["jsonrpc"] = json!("2.0");
        input.push_str(&format!(
            "Content-Length: {}\r\n\r\n{}",
            message.to_string().len(),
            message
        ));
    }
    let output = Command::new(assert_cmd::cargo::cargo_bin!("config-forge"))
        .args(["lsp", "--stdio"])
        .write_stdin(input)
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let mut buffer = output.as_slice();
    let mut results = vec![];
    while let Some(message) = Message::read(&mut buffer).unwrap() {
        results.push(serde_json::to_value(message).unwrap());
    }
    results
}

fn open(text: &str) -> Value {
    json!({"method":"textDocument/didOpen","params":{"textDocument":{"uri":URI,"version":1,"languageId":"configforge-cfs","text":text}}})
}

fn query(id: i32, method: &str, line: u32, character: u32) -> Value {
    json!({"id":id,"method":format!("textDocument/{method}"),"params":{"textDocument":{"uri":URI},"position":{"line":line,"character":character}}})
}

fn exchange(messages: Vec<Value>) -> Vec<Value> {
    let mut all = vec![
        json!({"id":0,"method":"initialize","params":{"capabilities":{}}}),
        json!({"method":"initialized","params":{}}),
    ];
    all.extend(messages);
    all.push(json!({"id":100,"method":"shutdown","params":null}));
    all.push(json!({"method":"exit"}));
    let mut replies = session(all);
    assert_eq!(replies.pop().unwrap()["id"], 100);
    assert_eq!(
        replies.remove(0)["result"]["capabilities"]["textDocumentSync"]["change"],
        2
    );
    replies
}

#[test]
fn utf16_incremental_edits_and_diagnostic_lifecycle() {
    let line = "project { name = \"测试🎲\"; ";
    let column = line.encode_utf16().count();
    let change = |version: i32, changes: Value| json!({"method":"textDocument/didChange","params":{"textDocument":{"uri":URI,"version":version},"contentChanges":changes}});
    let replies = exchange(vec![
        open(&format!("// comment\r\n{line}?}}")),
        change(
            2,
            json!([{"range":{"start":{"line":1,"character":column},"end":{"line":1,"character":column+1}},"text":""},
        {"range":{"start":{"line":1,"character":column},"end":{"line":1,"character":column}},"text":"input = \"missing\";"}]),
        ),
        change(1, json!([{"text":"?"}])),
        change(3, json!([{"text":"struct Wrong {"}])),
        json!({"method":"textDocument/didClose","params":{"textDocument":{"uri":URI}}}),
        query(7, "completion", 0, 0),
    ]);
    assert_eq!(replies.len(), 5, "{replies:?}");
    assert_eq!(
        replies[0]["params"]["diagnostics"][0]["range"]["start"],
        json!({"line":1,"character":column})
    );
    assert_eq!(
        replies[1]["params"]["diagnostics"],
        json!([]),
        "{replies:?}"
    );
    assert_eq!(replies[1]["params"]["version"], 2);
    assert_eq!(replies[2]["params"]["version"], 3);
    assert_eq!(replies[2]["params"]["diagnostics"][0]["severity"], 1);
    assert_eq!(replies[3]["params"]["diagnostics"], json!([]));
    assert_eq!(replies[4]["error"]["code"], -32602);
}

#[test]
fn incomplete_fields_local_types_and_parameter_hints() {
    let text =
        "enum 状态 { Ready }\nstruct Item {\n  id: uint32 @range(1, \n  mode: \n  // comment";
    let replies = exchange(vec![
        open(text),
        query(1, "completion", 3, 8),
        query(2, "signatureHelp", 2, 23),
        query(3, "completion", 4, 12),
        query(4, "documentSymbol", 0, 0),
        query(5, "completion", 2, 14),
    ]);
    let labels = |i: usize| {
        replies[i]["result"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v["label"].as_str().unwrap())
            .collect::<Vec<_>>()
    };
    assert!(labels(1).contains(&"状态"));
    assert!(labels(1).contains(&"uint32"));
    assert_eq!(replies[2]["result"]["activeParameter"], 1, "{replies:?}");
    assert!(labels(3).is_empty());
    assert_eq!(replies[4]["result"][0]["name"], "状态");
    assert!(labels(5).contains(&"range"));
}

#[test]
fn protocol_requires_initialization_and_shutdown() {
    let replies = session(vec![
        query(1, "completion", 0, 0),
        json!({"id":2,"method":"initialize","params":{}}),
        json!({"id":3,"method":"unknown"}),
        json!({"id":4,"method":"shutdown"}),
        query(5, "completion", 0, 0),
        json!({"method":"exit"}),
    ]);
    assert_eq!(replies[0]["error"]["code"], -32002);
    assert_eq!(replies[2]["error"]["code"], -32601);
    assert_eq!(replies[4]["error"]["code"], -32600);
    Command::new(assert_cmd::cargo::cargo_bin!("config-forge"))
        .arg("lsp")
        .assert()
        .code(2);
}
