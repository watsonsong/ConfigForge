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

fn file_uri(path: &std::path::Path) -> String {
    url::Url::from_file_path(path).unwrap().to_string()
}

fn opened(uri: &str, lang: &str, text: &str) -> Value {
    json!({"method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"version":1,"languageId":lang,"text":text}}})
}

fn at(uri: &str, text: &str, method: &str, id: i32) -> Value {
    let prefix = &text[..text.rfind("State").unwrap()];
    let mut req = query(
        id,
        method,
        prefix.matches('\n').count() as u32,
        prefix.rsplit('\n').next().unwrap().encode_utf16().count() as u32 + 1,
    );
    req["params"]["textDocument"]["uri"] = json!(uri);
    req
}

fn answer(messages: &[Value], id: i32) -> &Value {
    let m = messages.iter().find(|m| m["id"] == id).unwrap();
    assert!(m.get("error").is_none(), "{m}");
    &m["result"]
}

#[test]
fn nine_format_pairs_use_source_ranges_and_direct_bindings() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    for (ext, definition) in [
        ("cfs", "enum State { Ready }"),
        ("yaml", "enums: {State: [Ready]}"),
        ("toml", "[[enums]]\nname='State'\nvalues=[{name='Ready'}]"),
    ] {
        let file = format!("游戏 Types.{ext}");
        let imported = root.join(&file);
        std::fs::write(&imported, definition).unwrap();
        for (lang, source) in [
            (
                "cfs",
                format!("import \"{file}\";\nstruct Test {{ mode: State[]; }}"),
            ),
            (
                "yaml",
                format!("imports: ['{file}']\nstructs: {{Test: {{fields: {{mode: State}}}}}}"),
            ),
            (
                "toml",
                format!(
                    "imports=['{file}']\n[[structs]]\nname='Test'\nfields=[{{name='mode',type='State'}}]"
                ),
            ),
        ] {
            let uri = file_uri(&root.join(format!("ConfigForge.{lang}")));
            let replies = exchange(vec![
                opened(&uri, lang, &source),
                at(&uri, &source, "definition", 1),
                at(&uri, &source, "hover", 2),
                at(&uri, &source, "references", 3),
                at(&uri, &source, "completion", 4),
            ]);
            let target = answer(&replies, 1);
            assert_eq!(
                target["uri"],
                file_uri(&imported),
                "{lang}->{ext}: {replies:?}"
            );
            let prefix = definition.split_once("State").unwrap().0;
            assert_eq!(
                target["range"]["start"],
                json!({"line":prefix.matches('\n').count(),"character":prefix.rsplit('\n').next().unwrap().len()})
            );
            assert!(
                answer(&replies, 2)["contents"]["value"]
                    .as_str()
                    .unwrap()
                    .contains("Ready")
            );
            assert_eq!(answer(&replies, 3)[0]["uri"], uri);
            assert!(
                answer(&replies, 4)
                    .as_array()
                    .is_some_and(|a| a.iter().any(|item| item["label"] == "State")),
                "{lang}->{ext}: {replies:?}"
            );
        }
    }
}

#[test]
fn cycles_unsaved_overlays_removal_and_ambiguity() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let child = root.join("Types.yml");
    let yaml = "imports: [ConfigForge.cfs]\nenums: {State: [Ready]}";
    std::fs::write(&child, yaml).unwrap();
    std::fs::write(root.join("Other.cfs"), "enum State { Busy }").unwrap();
    std::fs::write(root.join("Bridge.cfs"), "import \"Types.yml\";").unwrap();
    let uri = file_uri(&root.join("ConfigForge.cfs"));
    let item = "struct Test { mode: State; }";
    let source = format!("import \"Types.yml\";\n{item}");
    let change = |version: i32, text: &str| json!({"method":"textDocument/didChange","params":{"textDocument":{"uri":uri,"version":version},"contentChanges":[{"text":text}]}});
    let ambiguous = format!("import \"Other.cfs\";\n{source}");
    let indirect = format!("import \"Bridge.cfs\";\n{item}");
    let replies = exchange(vec![
        opened(&uri, "cfs", &source),
        opened(&file_uri(&child), "yaml", "enums: {Changed: [Ready]}"),
        at(&uri, &source, "definition", 1),
        json!({"method":"textDocument/didClose","params":{"textDocument":{"uri":file_uri(&child)}}}),
        at(&uri, &source, "definition", 2),
        change(2, &ambiguous),
        at(&uri, &ambiguous, "definition", 3),
        change(3, &indirect),
        at(&uri, &indirect, "definition", 4),
        change(4, item),
        at(&uri, item, "definition", 5),
        change(5, "import \"Types.yml\";\nstruct Test { mode: "),
        json!({"id":6,"method":"textDocument/completion","params":{"textDocument":{"uri":uri},"position":{"line":1,"character":20}}}),
    ]);
    for id in [1, 3, 4, 5] {
        assert!(answer(&replies, id).is_null(), "{replies:?}");
    }
    assert_eq!(answer(&replies, 2)["uri"], file_uri(&child));
    assert!(
        answer(&replies, 6)
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["label"] == "State")
    );
    assert!(replies.iter().any(|r| {
        r["params"]["diagnostics"][0]["message"]
            .as_str()
            .is_some_and(|s| s.contains("Ambiguous"))
    }));
}

#[test]
fn incomplete_yaml_and_toml_complete_types_only_in_fields() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    std::fs::write(root.join("Types.cfs"), "enum State { Busy }").unwrap();
    for (lang, source) in [
        (
            "yaml",
            "imports: [Types.cfs]\nstructs:\n  Item:\n    fields:\n      mode: ",
        ),
        (
            "toml",
            "imports=['Types.cfs']\n[[structs]]\nname='Item'\n[[structs.fields]]\nname='mode'\ntype = ",
        ),
    ] {
        let uri = file_uri(&root.join(format!("ConfigForge.{lang}")));
        let mut request = at(&uri, &format!("{source}State"), "completion", 1);
        request["params"]["position"]["character"] = json!(source.lines().last().unwrap().len());
        let replies = exchange(vec![opened(&uri, lang, source), request]);
        let selected = answer(&replies, 1)
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["label"] == "State")
            .unwrap();
        if lang == "toml" {
            assert_eq!(selected["insertText"], "\"State\"");
        }
    }
    let uri = file_uri(&root.join("ConfigForge.yaml"));
    let source = "imports: [Types.cfs]\nproject: {name: State}";
    let replies = exchange(vec![
        opened(&uri, "yaml", source),
        at(&uri, source, "completion", 1),
    ]);
    assert!(answer(&replies, 1).is_null());
}

#[test]
fn workspace_roots_isolate_bindings_and_ignore_unrelated_toml() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let a = root.join("a");
    let b = root.join("b");
    let mut messages = vec![
        json!({"id":0,"method":"initialize","params":{"workspaceFolders":[
        {"uri":file_uri(&a),"name":"a"},{"uri":file_uri(&b),"name":"b"}]}}),
    ];
    let source = "import \"Types.yaml\"; struct Item { mode: State; }";
    for folder in [&a, &b] {
        std::fs::create_dir(folder).unwrap();
        std::fs::write(folder.join("Types.yaml"), "enums: {State: [Idle]}").unwrap();
        messages.push(opened(
            &file_uri(&folder.join("ConfigForge.cfs")),
            "cfs",
            source,
        ));
    }
    let uri = file_uri(&a.join("ConfigForge.cfs"));
    let unrelated = file_uri(&a.join("Cargo.toml"));
    let escape = "import \"../b/Types.yaml\"; struct Other { mode: State; }";
    let bad = file_uri(&a.join("Other.cfs"));
    messages.extend([
        at(&uri, source, "references", 1),
        opened(&bad, "cfs", escape),
        at(&bad, escape, "definition", 2),
        opened(&unrelated, "toml", "name='State'"),
        at(&unrelated, "name='State'", "completion", 3),
        json!({"id":4,"method":"shutdown"}),
        json!({"method":"exit"}),
    ]);
    let replies = session(messages);
    assert_eq!(answer(&replies, 1).as_array().unwrap().len(), 1);
    assert_eq!(answer(&replies, 1)[0]["uri"], uri);
    assert!(answer(&replies, 2).is_null());
    assert!(answer(&replies, 3).is_null());
    assert!(!replies.iter().any(|r| r["params"]["uri"] == unrelated));
}
