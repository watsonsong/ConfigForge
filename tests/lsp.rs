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
    let text = "enum 状态 { Ready }\nstruct Item {\n  @range(1, \n  mode: \n  // comment";
    let replies = exchange(vec![
        open(text),
        query(1, "completion", 3, 8),
        query(2, "signatureHelp", 2, 12),
        query(3, "completion", 4, 12),
        query(4, "documentSymbol", 0, 0),
        query(5, "completion", 2, 3),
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
    assert!(labels(1).contains(&"u32"));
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
                format!("import \"{file}\";\nstruct Test {{ mode: list<State>; }}"),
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

fn rename(uri: &str, text: &str, id: i32, name: &str) -> Value {
    let mut req = at(uri, text, "rename", id);
    req["params"]["newName"] = json!(name);
    req
}

fn actions(uri: &str, id: i32) -> Value {
    json!({"id":id,"method":"textDocument/codeAction","params":{
        "textDocument":{"uri":uri},
        "range":{"start":{"line":0,"character":0},"end":{"line":20,"character":0}},
        "context":{"diagnostics":[],"only":["quickfix"]}
    }})
}

#[test]
fn rename_preview_is_versioned_and_only_touches_bound_types() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let main = file_uri(&root.join("ConfigForge.cfs"));
    let other = file_uri(&root.join("Other.cfs"));
    let yaml = root.join("Types.yaml");
    let toml = root.join("Items.toml");
    std::fs::write(&yaml, "enums: {State: [Ready]}").unwrap();
    std::fs::write(&toml,"imports=['Types.yaml']\n[[structs]]\nname='Inventory'\nfields=[{name='State',type='State[]'}]").unwrap();
    let source = "import \"Types.yaml\"; import \"Items.toml\";\n// State\nstruct Item { State: string = \"State\"; mode: list<State>; }";
    let messages = exchange(vec![
        opened(&main, "cfs", source),
        opened(&other, "cfs", "enum State { Busy }"),
        at(&main, source, "prepareRename", 1),
        rename(&main, source, 2, "Mode"),
        rename(&main, source, 3, "Inventory"),
        rename(&main, source, 4, "uint32"),
        rename(&main, source, 5, "not valid"),
        at(&main, source, "prepareRename", 6),
        json!({"method":"textDocument/didChange","params":{"textDocument":{"uri":main,"version":2},
            "contentChanges":[{"text":format!("{source}\n")}]}}),
        rename(&main, source, 7, "Mode"),
    ]);
    assert_eq!(answer(&messages, 1)["placeholder"], "State");
    let changes = answer(&messages, 2)["documentChanges"].as_array().unwrap();
    assert_eq!(changes.len(), 3);
    for change in changes {
        let doc = &change["textDocument"];
        assert_ne!(doc["uri"], other);
        assert_eq!(change["edits"].as_array().unwrap().len(), 1);
        assert_eq!(change["edits"][0]["newText"], "Mode");
        if doc["uri"] == main {
            assert_eq!(doc["version"], 1);
            assert_eq!(
                change["edits"][0]["range"]["start"]["character"],
                source.lines().last().unwrap().rfind("State").unwrap()
            );
        } else {
            assert!(doc["version"].is_null());
        }
    }
    for id in [3, 4, 5, 7] {
        assert_eq!(
            messages.iter().find(|m| m["id"] == id).unwrap()["error"]["code"],
            -32803
        );
    }
    assert_eq!(
        std::fs::read_to_string(yaml).unwrap(),
        "enums: {State: [Ready]}"
    );
}

#[test]
fn cfs_format_semantic_tokens_and_fixes() {
    let text = "enum State{Ready}\nstruct Item{mode:State;bad:Stte;}";
    let format = json!({"id":1,"method":"textDocument/formatting","params":{"textDocument":{"uri":URI},"options":{"tabSize":2,"insertSpaces":true}}});
    let tokens = json!({"id":2,"method":"textDocument/semanticTokens/full","params":{"textDocument":{"uri":URI}}});
    let messages = exchange(vec![open(text), format, tokens, actions(URI, 3)]);
    assert_eq!(
        answer(&messages, 1)[0]["newText"],
        "enum State {\n  Ready\n}\nstruct Item {\n  mode: State;\n  bad: Stte;\n}"
    );
    assert_eq!(
        answer(&messages, 2)["data"],
        json!([
            0, 5, 5, 0, 1, 0, 6, 5, 3, 1, 1, 7, 4, 1, 1, 0, 5, 4, 2, 1, 0, 5, 5, 0, 0, 0, 6, 3, 2,
            1
        ])
    );
    let fix = &answer(&messages, 3)[0]["edit"]["documentChanges"][0];
    assert_eq!(fix["textDocument"]["version"], 1);
    assert_eq!(fix["edits"][0]["newText"], "State");
    let missing = exchange(vec![
        open("struct S { id: int // comment\n}"),
        actions(URI, 1),
    ]);
    let edit = &answer(&missing, 1)[0]["edit"]["documentChanges"][0]["edits"][0];
    assert_eq!(edit["newText"], ";", "{missing:?}");
    assert_eq!(edit["range"]["start"], json!({"line":0,"character":18}));
}

#[test]
fn suggest_direct_import_only_for_one_unambiguous_type() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let uri = file_uri(&root.join("ConfigForge.cfs"));
    std::fs::write(root.join("Types.yml"), "enums: {State: [Ready]}").unwrap();
    std::fs::write(root.join("Bridge.cfs"), "import \"Types.yml\";").unwrap();
    let source = "import \"Bridge.cfs\";\r\nstruct S { mode: State; }";
    let replies = exchange(vec![opened(&uri, "cfs", source), actions(&uri, 1)]);
    assert_eq!(
        answer(&replies, 1)[0]["edit"]["documentChanges"][0]["edits"][0]["newText"],
        "import \"Types.yml\";\r\n"
    );
    std::fs::write(
        root.join("Bridge.cfs"),
        "import \"Types.yml\"; import \"Another.cfs\";",
    )
    .unwrap();
    std::fs::write(root.join("Another.cfs"), "enum State { Other }").unwrap();
    let replies = exchange(vec![opened(&uri, "cfs", source), actions(&uri, 1)]);
    assert_eq!(answer(&replies, 1), &json!([]));
}

#[test]
fn schema_providers_are_scoped_and_refresh_after_dependency_changes() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let main = file_uri(&root.join("ConfigForge.cfs"));
    let child = root.join("Types.yaml");
    std::fs::write(&child, "enums: {State: [Idle]}").unwrap();
    let tokens = |id| json!({"method":"textDocument/semanticTokens/full","id":id,"params":{"textDocument":{"uri":main}}});
    let messages = session(vec![
        json!({"id":0,"method":"initialize","params":{"capabilities":{
            "textDocument":{"formatting":{"dynamicRegistration":true},"semanticTokens":{"dynamicRegistration":true}},
            "workspace":{"semanticTokens":{"refreshSupport":true}}
        }}}),
        json!({"method":"initialized","params":{}}),
        opened(
            &main,
            "cfs",
            "import \"Types.yaml\";\nstruct Item { mode: State; }",
        ),
        tokens(1),
        opened(
            &file_uri(&child),
            "yaml",
            "structs: {State: {fields: {id: int}}}",
        ),
        tokens(2),
        json!({"id":3,"method":"textDocument/formatting","params":{"textDocument":{"uri":file_uri(&child)},"options":{"tabSize":2,"insertSpaces":true}}}),
        json!({"id":4,"method":"shutdown"}),
        json!({"method":"exit"}),
    ]);
    let registration = messages
        .iter()
        .find(|m| m["method"] == "client/registerCapability")
        .unwrap();
    let registrations = registration["params"]["registrations"].as_array().unwrap();
    assert_eq!(registrations.len(), 2);
    for r in registrations {
        assert_eq!(
            r["registerOptions"]["documentSelector"],
            if r["method"] == "textDocument/semanticTokens" {
                json!([{"language":"configforge-cfs"},{"scheme":"file","pattern":"**/*.{toml,yaml,yml}"}])
            } else {
                json!([{"language":"configforge-cfs"}])
            }
        );
    }
    assert!(
        messages
            .iter()
            .any(|m| m["method"] == "workspace/semanticTokens/refresh")
    );
    assert_eq!(answer(&messages, 1)["data"][13], 0);
    assert_eq!(answer(&messages, 2)["data"][13], 1);
    assert!(answer(&messages, 3).is_null());
}

#[test]
fn reject_ambiguous_or_unlocatable_references() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let main = file_uri(&root.join("ConfigForge.cfs"));
    std::fs::write(root.join("Types.yml"), "enums: {State: [Idle]}").unwrap();
    std::fs::write(root.join("Also.cfs"), "enum State { Other }").unwrap();
    std::fs::write(
        root.join("Escaped.toml"),
        r#"imports=['Types.yml']
[[structs]]
name='Other'
fields=[{name='mode',type="St\u0061te"}]
"#,
    )
    .unwrap();
    for file in ["Also.cfs", "Escaped.toml"] {
        let text =
            format!("import \"Types.yml\"; import \"{file}\"; struct Test {{ mode: State; }}");
        let messages = exchange(vec![
            opened(&main, "cfs", &text),
            at(&main, &text, "prepareRename", 1),
            rename(&main, &text, 2, "Mode"),
        ]);
        assert!(answer(&messages, 1).is_null());
        assert_eq!(
            messages.iter().find(|m| m["id"] == 2).unwrap()["error"]["code"],
            -32803
        );
    }
}

fn request_at(uri: &str, text: &str, needle: &str, id: i32, method: &str) -> Value {
    let prefix = &text[..text.rfind(needle).unwrap()];
    let mut r = query(
        id,
        method,
        prefix.matches('\n').count() as u32,
        prefix.rsplit('\n').next().unwrap().encode_utf16().count() as u32,
    );
    r["params"]["textDocument"]["uri"] = json!(uri);
    r
}

fn member(uri: &str, text: &str, needle: &str, id: i32, new: &str) -> Value {
    let mut r = request_at(uri, text, needle, id, "rename");
    r["params"]["newName"] = json!(new);
    r
}

fn check_edits(messages: &[Value], id: i32, count: usize) {
    let changes = answer(messages, id)["documentChanges"].as_array().unwrap();
    assert_eq!(
        changes
            .iter()
            .map(|c| c["edits"].as_array().unwrap().len())
            .sum::<usize>(),
        count,
        "request {id}: {changes:?}"
    );
}

#[test]
fn rename_members_across_frontends() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let main = file_uri(&root.join("ConfigForge.cfs"));
    let aux = file_uri(&root.join("Child.toml"));
    let yaml = file_uri(&root.join("Parent.yaml"));
    let parent = r#"assets:
  search_paths: [{name: game, root: game, kind: filesystem}]
asset_kinds:
  Icon: {search_paths: [game]}
tables:
  items:
    kind: collection
    sources: [{path: items.csv}]
    fields: {id: int, amount: int}
    primary_index: by_id
    indexes:
      by_id: {unique: true, fields: [id]}
"#;
    let child = r#"imports=["Parent.yaml"]
[[asset_kinds]]
name="Thumbnail"
extends="Icon"
[[tables]]
name="prices"
kind="collection"
sources = [{ path = "items.csv" }]
fields=[{name="id",type="int"},{name="amount",type="int"},{name="picture",type="asset",asset_kind="Icon"}]
foreign_keys=[{name="item",fields=["id"],target_table="items",target_index="by_id"}]
validators=[{kind="cross_table_compare",relation="item",left="amount",op="<=",right="amount"}]
"#;
    let source = r#"import "Parent.yaml"; import "Child.toml";
collection goods {
    source csv("items.csv");
    @ref(items) id: int;
    @asset_kind(Icon) icon: asset;
    primary unique index by_id(id);
}"#;
    std::fs::write(root.join("Parent.yaml"), parent).unwrap();
    std::fs::write(root.join("Child.toml"), child).unwrap();
    let messages = exchange(vec![
        opened(&main, "cfs", source),
        member(&main, source, "id);", 1, "goods_id"),
        member(&main, source, "items)", 2, "products"),
        member(&main, source, "Icon)", 3, "Sprite"),
        member(&aux, child, "item\"", 4, "product"),
        member(&aux, child, "by_id", 5, "pk"),
        member(&aux, child, "amount", 6, "maximum"),
        member(&yaml, parent, "game]", 7, "content"),
        member(&aux, child, "id\"]", 8, "product_id"),
        member(&aux, child, "id\"]", 9, "amount"),
    ]);
    for (id, count) in [
        (1, 2),
        (2, 3),
        (3, 4),
        (4, 2),
        (5, 3),
        (6, 2),
        (7, 2),
        (8, 2),
    ] {
        check_edits(&messages, id, count)
    }
    assert_eq!(
        messages.iter().find(|m| m["id"] == 9).unwrap()["error"]["code"],
        -32803
    );
}

#[test]
fn rename_paths_filters_and_implicit_foreign_keys() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let main = file_uri(&root.join("ConfigForge.toml"));
    let source = r#"[[structs]]
name="Stats"
fields=[{name="value",type="int"}]
[[tables]]
name="scores"
kind="collection"
sources = [{ path = "scores.csv" }]
fields=[
  {name="stats",type="Stats"},
  {name="value",type="int"},
  {name="player",type="int",foreign_key={target_table="scores"}},
]
indexes=[{name="by_value",fields=["value"],where={value="value"},order_by=[{field="value",direction="asc"}]}]
foreign_keys=[{name="other",fields=["player","value"],target_table="scores"}]
validators=[
  {kind="cross_table_compare",relation="player",left="value",op="<",right="value"},
  {kind="required_when",field="stats.value",when={field="value",equals="value"}}
]"#;
    let messages = exchange(vec![
        opened(&main, "toml", source),
        member(&main, source, "value\",when", 1, "points"),
        member(&main, source, "stats.value", 2, "attributes"),
        member(&main, source, "value\",equals", 3, "score"),
        member(&main, source, "player", 4, "person"),
        member(&main, source, "player", 5, "other"),
        member(&main, source, "other", 6, "player"),
        member(&main, source, "value\"}", 7, "literal"),
    ]);
    check_edits(&messages, 1, 2);
    check_edits(&messages, 2, 2);
    check_edits(&messages, 3, 8);
    check_edits(&messages, 4, 3);
    for id in [5, 6, 7] {
        assert_eq!(
            messages.iter().find(|m| m["id"] == id).unwrap()["error"]["code"],
            -32803
        );
    }
}

#[test]
fn rename_yaml_shorthand_cases_and_fragment_paths() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let main = file_uri(&root.join("ConfigForge.yaml"));
    let source = r#"structs:
  Reward:
    fields: {kind: string, code: int}
    foreign_keys:
      - name: target
        fields: [code]
        discriminator: kind
        cases: [{value: items, target_table: items, target_index: pk}]
tables:
  items:
    kind: collection
    sources: [{path: items.csv}]
    fields: {code: int, parent: {type: int, ref: items}}
    indexes: {pk: {fields: [code], unique: true}}
    fragments:
      weapon: {fields: {code: int, max: int}}
    rules:
      - compare: [weapon.code, "<=", weapon.max]
"#;
    let messages = exchange(vec![
        opened(&main, "yaml", source),
        member(&main, source, "items}", 1, "products"),
        member(&main, source, "code,", 2, "damage"),
        member(&main, source, "code]", 3, "id"),
        member(&main, source, "kind\n", 4, "category"),
        member(&main, source, "pk:", 5, "by_code"),
        member(&main, source, "items, target_table", 6, "literal"),
    ]);
    for (id, count) in [(1, 3), (2, 2), (3, 2), (4, 2), (5, 2)] {
        check_edits(&messages, id, count)
    }
    assert_eq!(
        messages.iter().find(|m| m["id"] == 6).unwrap()["error"]["code"],
        -32803
    );
}

fn labels(messages: &[Value], id: i32) -> Vec<&str> {
    answer(messages, id)
        .as_array()
        .unwrap_or_else(|| panic!("no items for {id}"))
        .iter()
        .map(|v| v["label"].as_str().unwrap())
        .collect()
}

#[test]
fn navigate_and_complete_scoped_members() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let yaml = file_uri(&root.join("Model.yaml"));
    let main = file_uri(&root.join("ConfigForge.toml"));
    let child = file_uri(&root.join("Goods.cfs"));
    let model = r#"assets:
  search_paths: [{name: game, root: game, kind: filesystem}]
asset_kinds:
  Sprite: {search_paths: [game]}
structs:
  Stats: {fields: {power: int}}
tables:
  items:
    kind: collection
    sources: [{path: items.csv}]
    fields: {id: int, amount: int, stats: Stats}
    indexes: {pk: {fields: [id], unique: true, primary: true}}
"#;
    let goods = r#"import "Model.yaml";
collection goods {
    source csv("goods.csv");
    @ref(items) id: int;
    @asset_kind(Sprite) art: asset;
    primary unique index by_id(id);
}"#;
    let project = r#"imports=["Model.yaml","Goods.cfs"]
[[asset_kinds]]
name="Button"
extends="Sprite"
search_paths=["game"]
[[tables]]
name="prices"
kind="collection"
sources = [{ path = "prices.csv" }]
fields=[{name="id",type="int",foreign_key={target_table="items"}},{name="amount",type="int"}]
foreign_keys=[{name="item",fields=["id"],target_table="items",target_index="pk"}]
validators=[{kind="cross_table_compare",relation="item",left="amount",op="<=",right="amount"}]"#;
    let ask = |needle, id, method| request_at(&main, project, needle, id, method);
    let cfs = |needle, id, method| request_at(&child, goods, needle, id, method);
    let mut refs = cfs("items)", 9, "references");
    refs["params"]["context"] = json!({"includeDeclaration":true});
    let messages = exchange(vec![
        opened(&main, "toml", project),
        opened(&child, "cfs", goods),
        opened(&yaml, "yaml", model),
        ask("amount", 1, "definition"),
        ask("pk", 2, "definition"),
        ask("item\",left", 3, "definition"),
        cfs("Sprite", 4, "definition"),
        ask("game", 5, "definition"),
        cfs("id);", 6, "definition"),
        cfs("Sprite", 7, "references"),
        ask("game", 8, "references"),
        refs,
        ask("amount", 10, "completion"),
        ask("item\",left", 11, "completion"),
        ask("pk", 12, "completion"),
        cfs("Sprite", 13, "completion"),
        cfs("id);", 14, "completion"),
        cfs("items)", 15, "completion"),
        ask("game", 16, "completion"),
        ask("prices.csv", 17, "completion"),
        cfs("by_id", 18, "references"),
        request_at(&yaml, model, "id]", 19, "completion"),
        ask("id\"]", 20, "references"),
        ask("amount", 21, "hover"),
        ask("pk", 22, "hover"),
        ask("item\",left", 23, "hover"),
        cfs("Sprite", 24, "hover"),
        ask("game", 25, "hover"),
        cfs("items)", 26, "hover"),
        semantic(&main, 27),
        semantic(&yaml, 28),
        semantic(&child, 29),
        ask("prices.csv", 30, "hover"),
    ]);
    for (id, uri, line) in [
        (1, &yaml, 10),
        (2, &yaml, 11),
        (3, &main, 10),
        (4, &yaml, 3),
        (5, &yaml, 1),
        (6, &child, 3),
    ] {
        assert_eq!(answer(&messages, id)["uri"], *uri, "request {id}");
        assert_eq!(answer(&messages, id)["range"]["start"]["line"], line);
    }
    for (id, count) in [(7, 2), (8, 2), (9, 4), (18, 0), (20, 1)] {
        assert_eq!(
            answer(&messages, id).as_array().unwrap().len(),
            count,
            "request {id}"
        );
    }
    assert_eq!(labels(&messages, 10), ["amount", "id", "stats"]);
    assert_eq!(labels(&messages, 11), ["id", "item"]);
    assert_eq!(labels(&messages, 12), ["pk"]);
    assert_eq!(labels(&messages, 13), ["Sprite"]);
    assert_eq!(labels(&messages, 14), ["art", "id"]);
    assert_eq!(labels(&messages, 15), ["goods", "items"]);
    assert_eq!(labels(&messages, 16), ["game"]);
    assert!(answer(&messages, 17).is_null());
    assert_eq!(labels(&messages, 19), ["amount", "id", "stats"]);
    for (id, expected) in [
        (21, "items.amount: int"),
        (22, "items.pk(id)"),
        (23, "item(id) → items.pk"),
        (24, "asset kind Sprite"),
        (25, "search path game"),
        (26, "table items"),
    ] {
        let hover = answer(&messages, id);
        assert!(
            hover["contents"]["value"]
                .as_str()
                .unwrap()
                .contains(expected),
            "{id}: {hover}"
        );
        assert!(hover["range"].is_object());
    }
    assert!(answer(&messages, 30).is_null());
    for (id, text, expected) in [
        (
            27,
            project,
            vec![
                ("item", 8, 1),
                ("item", 8, 0),
                ("pk", 7, 0),
                ("game", 6, 0),
                ("amount", 2, 0),
            ],
        ),
        (
            28,
            model,
            vec![
                ("game", 6, 1),
                ("Sprite", 5, 1),
                ("items", 4, 1),
                ("pk", 7, 1),
            ],
        ),
        (
            29,
            goods,
            vec![
                ("items", 4, 0),
                ("Sprite", 5, 0),
                ("id", 2, 0),
                ("by_id", 7, 1),
            ],
        ),
    ] {
        let mut line = 0;
        let mut end = 0;
        let mut column = 0;
        let mut tokens = vec![];
        for group in answer(&messages, id)["data"]
            .as_array()
            .unwrap()
            .as_chunks::<5>()
            .0
        {
            let val = |i: usize| group[i].as_u64().unwrap() as usize;
            if val(0) > 0 {
                line += val(0);
                column = 0;
                end = 0;
            }
            column += val(1);
            assert!(column >= end);
            end = column + val(2);
            tokens.push((
                &text.lines().nth(line).unwrap()[column..end],
                val(3),
                val(4),
            ));
        }
        for token in expected {
            assert!(tokens.contains(&token), "{id}: {token:?} {tokens:?}")
        }
    }
    for uri in [&main, &yaml, &child] {
        assert!(last_diagnostics(&messages, uri).is_empty());
    }
}

#[test]
fn member_completion_while_typing() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    std::fs::write(
        root.join("Models.cfs"),
        "asset_kind Icon {} collection items { source csv(\"items.csv\"); id: int; }",
    )
    .unwrap();
    for (lang, text, candidates) in [
        (
            "cfs",
            "import \"Models.cfs\"; collection goods { source csv(\"goods.csv\"); @ref(",
            vec!["goods", "items"],
        ),
        (
            "cfs",
            "import \"Models.cfs\"; struct Item { @asset_kind(Ic",
            vec!["Icon"],
        ),
        (
            "cfs",
            "collection goods { source csv(\"goods.csv\"); id: int; primary unique index pk(",
            vec!["id"],
        ),
        (
            "toml",
            "imports=['Models.cfs']\n[[asset_kinds]]\nname='Fancy'\nextends = ",
            vec!["Icon"],
        ),
        (
            "yaml",
            "imports: [Models.cfs]\nstructs:\n  Item:\n    fields:\n      id:\n        type: int\n        ref: ",
            vec!["items"],
        ),
    ] {
        let uri = file_uri(&root.join(format!("ConfigForge.{lang}")));
        let messages = exchange(vec![
            opened(&uri, lang, text),
            request_at(&uri, text, "", 1, "completion"),
        ]);
        assert_eq!(labels(&messages, 1), candidates, "{text}");
        if lang == "toml" {
            assert_eq!(answer(&messages, 1)[0]["textEdit"]["newText"], "\"Icon\"");
        }
    }
}

#[test]
fn nested_fields_and_visibility_follow_direct_imports() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let uri = file_uri(&root.join("ConfigForge.toml"));
    let types = root.join("Types.cfs");
    std::fs::write(&types, "struct Stats { power: int; } asset_kind Icon {}").unwrap();
    std::fs::write(root.join("Bridge.cfs"), "import \"Types.cfs\";").unwrap();
    std::fs::write(root.join("Other.cfs"), "asset_kind Icon {}").unwrap();
    let body = r#"[[tables]]
name="items"
kind="collection"
sources = [{ path = "items.csv" }]
fields=[{name="stats",type="Stats"},{name="icon",type="asset",asset_kind="Icon"}]
validators=[{kind="required_when",field="stats.power",when={field="icon",equals="Icon"}}]"#;
    let change = |version, imports: &str| json!({"method":"textDocument/didChange","params":{"textDocument":{"uri":uri,"version":version},"contentChanges":[{"text":format!("imports=[{imports}]\n{body}")}]}});
    let source = format!("imports=['Bridge.cfs']\n{body}");
    let ask = |needle, id, method| request_at(&uri, &source, needle, id, method);
    let messages = exchange(vec![
        opened(&uri, "toml", &source),
        ask("power", 1, "definition"),
        ask("Icon\"}]\n", 2, "definition"),
        change(2, "'Types.cfs'"),
        ask("power", 3, "definition"),
        ask("power", 4, "completion"),
        ask("stats.power", 5, "completion"),
        ask("Icon\"}]", 6, "definition"),
        change(3, "'Types.cfs','Other.cfs'"),
        ask("Icon\"}]\n", 7, "definition"),
        ask("Icon\"}]\n", 8, "completion"),
    ]);
    for id in [1, 2, 7] {
        assert!(answer(&messages, id).is_null())
    }
    assert_eq!(answer(&messages, 3)["uri"], file_uri(&types));
    assert_eq!(labels(&messages, 4), ["power"]);
    assert_eq!(labels(&messages, 5), ["icon", "stats"]);
    assert_eq!(answer(&messages, 6)["uri"], file_uri(&types));
    assert!(labels(&messages, 8).is_empty());
}

fn semantic(uri: &str, id: i32) -> Value {
    json!({"id":id,"method":"textDocument/semanticTokens/full","params":{"textDocument":{"uri":uri}}})
}

fn last_diagnostics<'a>(messages: &'a [Value], uri: &str) -> &'a [Value] {
    messages
        .iter()
        .rev()
        .find(|m| m["method"] == "textDocument/publishDiagnostics" && m["params"]["uri"] == uri)
        .unwrap()["params"]["diagnostics"]
        .as_array()
        .unwrap()
}

#[test]
fn diagnose_and_fix_only_bound_member_positions() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let uri = file_uri(&root.join("ConfigForge.yaml"));
    let source = r#"assets:
  search_paths: [{name: game, root: gmme}]
asset_kinds:
  Icon: {search_paths: [gmme]}
tables:
  items:
    kind: collection
    sources: [{path: items.csv}]
    fields: {id: int, icon: {type: asset, asset_kind: Ico}}
    indexes: {pk: {fields: [idd], unique: true}}
  prices:
    kind: collection
    sources: [{path: item.csv}]
    fields: {idd: int, other: {type: int, ref: item}}
    foreign_keys: [{name: parent, fields: [idd], target_table: items, target_index: pkk}]
    validators: [{kind: cross_table_compare, relation: paren, left: idd, op: "<", right: id}]
"#;
    let messages = exchange(vec![opened(&uri, "yaml", source), actions(&uri, 1)]);
    let diagnostics = last_diagnostics(&messages, &uri);
    let fixes = answer(&messages, 1).as_array().unwrap();
    assert_eq!(diagnostics.len(), 6, "{diagnostics:?}");
    assert_eq!(fixes.len(), 6, "{fixes:?}");
    for (line, old, new) in [
        (3, "gmme", "game"),
        (8, "Ico", "Icon"),
        (9, "idd", "id"),
        (13, "item", "items"),
        (14, "pkk", "pk"),
        (15, "paren", "parent"),
    ] {
        let col = source.lines().nth(line).unwrap().rfind(old).unwrap();
        let d = diagnostics
            .iter()
            .find(|d| d["range"]["start"] == json!({"line":line,"character":col}))
            .unwrap();
        assert!(d["message"].as_str().unwrap().contains(old));
        let edit = fixes
            .iter()
            .map(|f| &f["edit"]["documentChanges"][0])
            .find(|f| f["edits"][0]["range"] == d["range"])
            .unwrap();
        assert_eq!(edit["textDocument"]["version"], 1);
        assert_eq!(edit["edits"][0]["newText"], new);
    }
}

#[test]
fn member_import_fixes_and_ambiguity() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let uri = file_uri(&root.join("ConfigForge.cfs"));
    let defs = "asset_kind Icon {} collection items { source csv(\"items.csv\"); id: int; }";
    std::fs::write(root.join("Model.cfs"), defs).unwrap();
    std::fs::write(root.join("Other.cfs"), defs).unwrap();
    std::fs::write(root.join("Bridge.cfs"), "import \"Model.cfs\";").unwrap();
    let body = "struct Cost { @asset_kind(Icon) picture: asset; @ref(items) id: int; }";
    let source = format!("import \"Bridge.cfs\";\r\n{body}");
    let messages = exchange(vec![opened(&uri, "cfs", &source), actions(&uri, 1)]);
    assert_eq!(last_diagnostics(&messages, &uri).len(), 2);
    assert_eq!(answer(&messages, 1).as_array().unwrap().len(), 1);
    assert_eq!(
        answer(&messages, 1)[0]["edit"]["documentChanges"][0]["edits"][0]["newText"],
        "import \"Model.cfs\";\r\n"
    );
    let source = format!("import \"Model.cfs\"; import \"Other.cfs\";\n{body}");
    let messages = exchange(vec![
        opened(&uri, "cfs", &source),
        actions(&uri, 1),
        request_at(&uri, &source, "Icon", 2, "hover"),
    ]);
    let errors = last_diagnostics(&messages, &uri);
    assert_eq!(errors.len(), 2);
    assert!(
        errors
            .iter()
            .all(|d| d["message"].as_str().unwrap().contains("Ambiguous"))
    );
    assert_eq!(answer(&messages, 1), &json!([]));
    assert!(answer(&messages, 2).is_null());
}

#[test]
fn direct_import_edits_keep_lists_and_clear_diagnostics() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    std::fs::write(root.join("Kinds.cfs"), "asset_kind Icon {}").unwrap();
    std::fs::write(root.join("Bridge.cfs"), "import \"Kinds.cfs\";").unwrap();
    for (lang, text, insertion) in [
        (
            "toml",
            "imports = ['Bridge.cfs'] # existing\n[[asset_kinds]]\nname='Button'\nextends='Icon'",
            "\"Kinds.cfs\", ",
        ),
        (
            "yaml",
            "imports:\r\n  # existing\r\n  - Bridge.cfs\r\nasset_kinds: {Button: {extends: Icon}}",
            "  - \"Kinds.cfs\"\r\n",
        ),
        (
            "yaml",
            "imports: [Bridge.cfs]\nasset_kinds: {Button: {extends: Icon}}",
            "\"Kinds.cfs\", ",
        ),
    ] {
        let uri = file_uri(&root.join(format!("ConfigForge.{lang}")));
        let messages = exchange(vec![opened(&uri, lang, text), actions(&uri, 1)]);
        let edit = &answer(&messages, 1)[0]["edit"]["documentChanges"][0]["edits"][0];
        assert_eq!(edit["newText"], insertion, "{messages:?}");
        let start = &edit["range"]["start"];
        let at = text
            .split_inclusive('\n')
            .take(start["line"].as_u64().unwrap() as usize)
            .map(str::len)
            .sum::<usize>()
            + start["character"].as_u64().unwrap() as usize;
        let mut fixed = text.to_string();
        fixed.insert_str(at, insertion);
        let updated = exchange(vec![opened(&uri, lang, &fixed)]);
        assert!(last_diagnostics(&updated, &uri).is_empty(), "{fixed}");
    }
}

#[test]
fn foreign_key_targets_require_unique_indexes_and_matching_width() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let uri = file_uri(&root.join("ConfigForge.toml"));
    let text = r#"[[tables]]
name="items"
kind="collection"
sources = [{ path = "items.csv" }]
fields=[{name="id",type="int"},{name="region",type="int"}]
indexes=[{name="pair",fields=["id","region"],unique=true},{name="pk",fields=["id"],unique=true},{name="group",fields=["region"]}]
[[tables]]
name="cost"
kind="collection"
sources = [{ path = "cost.csv" }]
fields=[{name="id",type="int",foreign_key={target_table="items",target_index="pair"}},{name="region",type="int"}]
foreign_keys=[{name="item",fields=["id","region"],target_table="items",target_index="group"}]"#;
    let messages = exchange(vec![
        opened(&uri, "toml", text),
        request_at(&uri, text, "pair", 1, "completion"),
        request_at(&uri, text, "group", 2, "completion"),
        actions(&uri, 3),
    ]);
    let issues = last_diagnostics(&messages, &uri);
    assert_eq!(issues.len(), 2, "{issues:?}");
    assert!(
        issues
            .iter()
            .any(|d| d["message"].as_str().unwrap().contains("column count"))
    );
    assert!(
        issues
            .iter()
            .any(|d| d["message"].as_str().unwrap().contains("Non-unique"))
    );
    assert_eq!(labels(&messages, 1), ["pk"]);
    assert_eq!(labels(&messages, 2), ["pair"]);
    let fixes = answer(&messages, 3).as_array().unwrap();
    assert_eq!(fixes.len(), 2);
    for (old, new) in [("pair", "pk"), ("group", "pair")] {
        assert!(
            fixes
                .iter()
                .any(|f| f["title"] == format!("Change {old} to {new}"))
        );
    }
}

fn apply_suggestion(text: &str, action: &Value) -> String {
    let edit = &action["edit"]["documentChanges"][0]["edits"][0];
    let index = |position: &Value| {
        let line = position["line"].as_u64().unwrap() as usize;
        let col = position["character"].as_u64().unwrap() as usize;
        let start = text
            .split_inclusive('\n')
            .take(line)
            .map(str::len)
            .sum::<usize>();
        let chars = text[start..].encode_utf16().take(col).collect::<Vec<_>>();
        start + String::from_utf16(&chars).unwrap().len()
    };
    let mut fixed = text.to_owned();
    fixed.replace_range(
        index(&edit["range"]["start"])..index(&edit["range"]["end"]),
        edit["newText"].as_str().unwrap(),
    );
    fixed
}

#[test]
fn check_foreign_key_types_in_order_and_filter_fixes() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let uri = file_uri(&root.join("ConfigForge.toml"));
    std::fs::write(
        root.join("Items.yaml"),
        r#"enums: {Zone: [West], Team: [Red]}
tables:
  items:
    kind: collection
    sources: [{path: items.csv}]
    fields: {id: uint32, code: string, zone: Zone}
    indexes:
      pk: {fields: [id], unique: true, primary: true}
      by_code: {fields: [code], unique: true}
      pair: {fields: [id, zone], unique: true}
      reversed: {fields: [zone, id], unique: true}
"#,
    )
    .unwrap();
    let text = r#"imports=["Items.yaml"]
[[tables]]
name="goods"
kind="collection"
sources = [{ path = "goods.csv" }]
fields=[
 {name="id",type="uint32"},
 {name="zone",type="Zone"},
 {name="team",type="Team"},
 {name="item",type="string",foreign_key={target_table="items",target_index="pk"}},
 {name="list",type="int[]",foreign_key={target_table="items"}},
 {name="valid",type="uint32[]",foreign_key={target_table="items"}},
 {name="ref",type="int",validators=[{kind="foreign_key",target_table="items"}]},
]
foreign_keys=[
 {name="ordered",fields=["id","zone"],target_table="items",target_index="reversed"},
 {name="wrong_enum",fields=["id","team"],target_table="items",target_index="pair"}
]"#;
    let messages = exchange(vec![
        opened(&uri, "toml", text),
        actions(&uri, 1),
        request_at(&uri, text, "pk", 2, "completion"),
    ]);
    let problems = last_diagnostics(&messages, &uri);
    assert_eq!(problems.len(), 4, "{problems:?}");
    assert!(
        problems
            .iter()
            .all(|d| d["message"].as_str().unwrap().contains("Incompatible"))
    );
    assert!(
        problems
            .iter()
            .any(|d| d["message"].as_str().unwrap().contains("team (Team)"))
    );
    assert_eq!(labels(&messages, 2), ["by_code"]);
    let fixes = answer(&messages, 1).as_array().unwrap();
    assert_eq!(fixes.len(), 3, "{fixes:?}");
    for needle in [
        "type=\"uint32[]\",foreign_key",
        "target_index=\"by_code\"",
        "target_index=\"pair\"",
    ] {
        assert!(
            fixes
                .iter()
                .any(|f| apply_suggestion(text, f).matches(needle).count()
                    > text.matches(needle).count()),
            "{needle}"
        );
    }
}

#[test]
fn asset_kind_insertions_round_trip_across_formats() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    std::fs::write(root.join("Resources.cfs"), "asset_kind Icon {}").unwrap();
    for (lang, text) in [
        (
            "cfs",
            "import \"Resources.cfs\"; struct Art { icon: asset; }",
        ),
        (
            "cfs",
            "import \"Resources.cfs\"; struct Art { @required(true) icon: asset; }",
        ),
        (
            "yaml",
            "imports: [Resources.cfs]\nstructs: {Art: {fields: {icon: asset}}}",
        ),
        (
            "yaml",
            "imports: [Resources.cfs]\nstructs:\n  Art:\n    fields:\n      icon:\n        type: asset # keep",
        ),
        (
            "toml",
            "imports=['Resources.cfs']\n[[structs]]\nname='Art'\nfields=[{name='icon',type='asset'}]",
        ),
        (
            "toml",
            "imports=['Resources.cfs']\r\n[[structs]]\r\nname='Art'\r\n[[structs.fields]]\r\nname='icon'\r\ntype='asset'\r\n",
        ),
    ] {
        let uri = file_uri(&root.join(format!("ConfigForge.{lang}")));
        let messages = exchange(vec![opened(&uri, lang, text), actions(&uri, 1)]);
        let issues = last_diagnostics(&messages, &uri);
        assert_eq!(issues.len(), 1, "{text}: {issues:?}");
        assert_eq!(
            answer(&messages, 1)[0]["title"],
            "Use asset kind Icon",
            "{text}"
        );
        let fixed = apply_suggestion(text, &answer(&messages, 1)[0]);
        let updated = exchange(vec![opened(&uri, lang, &fixed)]);
        assert!(last_diagnostics(&updated, &uri).is_empty(), "{fixed}");
    }
}

#[test]
fn validate_inherited_asset_literals_and_cycles_without_file_access() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let uri = file_uri(&root.join("ConfigForge.yaml"));
    std::fs::write(
        root.join("Base.toml"),
        "[[asset_kinds]]\nname='Base'\nextension_policy='forbidden'",
    )
    .unwrap();
    let text = r#"imports: [Base.toml]
assets:
  search_paths: [{name: game, root: missing, mount: /Game}]
asset_kinds:
  Icon: {extends: Base}
  Mounted: {path_style: mounted, search_paths: [game]}
  A: {extends: B}
  B: {extends: A}
structs:
  Art:
    fields:
      ok: {type: asset, asset_kind: Icon, default: missing}
      path: {type: asset, asset_kind: Icon, default: "../unsafe"}
      icon: {type: asset, asset_kind: Icon, default: "ui/star.png"}
      mounted: {type: asset, asset_kind: Mounted, default: "/Other/icon"}
      bad: {type: string, asset_kind: Icon}
"#;
    let messages = exchange(vec![opened(&uri, "yaml", text), actions(&uri, 1)]);
    let issues = last_diagnostics(&messages, &uri);
    assert_eq!(issues.len(), 6, "{issues:?}");
    assert_eq!(
        issues
            .iter()
            .filter(|d| d["message"].as_str().unwrap().contains("cycle"))
            .count(),
        2
    );
    let fixes = answer(&messages, 1).as_array().unwrap();
    assert_eq!(fixes.len(), 2, "{fixes:?}");
    for fix in fixes {
        let fixed = apply_suggestion(text, fix);
        assert!(fixed.contains("\"ui/star\"") || fixed.contains("bad: {type: asset,"));
        let next = exchange(vec![opened(&uri, "yaml", &fixed)]);
        assert_eq!(last_diagnostics(&next, &uri).len(), 5);
    }
}

#[test]
fn check_primary_indexes_and_asset_rules_after_unsaved_changes() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let uri = file_uri(&root.join("ConfigForge.cfs"));
    let defs = file_uri(&root.join("Types.cfs"));
    let text = r#"import "Types.cfs";
struct Item { @ref(items) key: string; @asset_kind(Icon) icon: asset = "ui/star"; }"#;
    let initial = r#"collection items { source csv("items.csv"); id: int; }
asset_kind Icon { name_prefixes = ["T_"]; }"#;
    let fixed = r#"collection items { source csv("items.csv"); id: string; primary unique index pk(id); }
asset_kind Icon { allow_path_prefixes = ["ui/"]; }"#;
    let messages = exchange(vec![
        opened(&defs, "cfs", initial),
        opened(&uri, "cfs", text),
        json!({"method":"textDocument/didChange","params":{"textDocument":{"uri":defs,"version":2},"contentChanges":[{"text":fixed}]}}),
    ]);
    let first =
        &messages.iter().find(|m| m["params"]["uri"] == uri).unwrap()["params"]["diagnostics"];
    assert_eq!(first.as_array().unwrap().len(), 2, "{messages:?}");
    assert!(first.to_string().contains("primary index"));
    assert!(first.to_string().contains("prefix"));
    assert!(last_diagnostics(&messages, &uri).is_empty());
}

fn check_saved_project(entry: &std::path::Path, status: i32) -> Vec<Value> {
    let output = Command::new(assert_cmd::cargo::cargo_bin!("config-forge"))
        .args(["lsp", "--check-project"])
        .arg(entry)
        .output()
        .unwrap();
    let result: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(output.status.code(), Some(status), "{result}");
    assert_eq!(result["schema_version"], 1);
    result["diagnostics"].as_array().unwrap().clone()
}

#[test]
fn saved_assets_require_unique_verified_replacements() {
    use std::fs;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let entry = root.join("ConfigForge.yaml");
    let schema = r#"project: {name: Example, input: "."}
assets: {require_existing: true, case_sensitive: true, search_paths: [{name: game, root: "."}]}
asset_kinds: {Icon: {search_paths: [game], require_sidecars: ["{path}.meta"]}}
tables:
  pics:
    kind: collection
    sources: [{path: pics.csv}]
    fields:
      id: int
      art: {type: asset, asset_kind: Icon, default: "ui/icon.png"}
    indexes: {pk: {fields: [id], unique: true, primary: true}}
"#;
    fs::write(&entry, schema).unwrap();
    fs::create_dir(root.join("UI")).unwrap();
    for file in [
        "Icon.png",
        "Icon.png.meta",
        "A1.png",
        "A2.png",
        "A1.png.meta",
        "A2.png.meta",
        "Solo.png",
    ] {
        fs::write(root.join("UI").join(file), []).unwrap();
    }
    let csv = root.join("pics.csv");
    fs::write(&csv,"id,art\n,\n1,UI/Icon.png\n2,UI/A3.png\n3,UI/Solo.png\n4,UI/Icn.png\n5,UI/Missing.png\n6,ui/Icon.png\n").unwrap();
    let issues = check_saved_project(&entry, 1);
    assert_eq!(issues.len(), 6, "{issues:?}");
    let row = |n: usize| {
        issues
            .iter()
            .find(|d| {
                d["location"]["source_path"] == json!(csv)
                    && d["location"]["source_row_number"] == n
            })
            .unwrap()
    };
    assert!(row(4)["context"]["replacement"].is_null());
    assert!(row(5)["message"].as_str().unwrap().contains(".meta"));
    assert!(row(5)["context"]["replacement"].is_null());
    assert_eq!(row(6)["context"]["replacement"], "UI/Icon.png");
    assert!(row(7)["context"]["replacement"].is_null());
    assert_eq!(row(8)["context"]["replacement"], "UI/Icon.png");
    let default = issues
        .iter()
        .find(|d| d["location"]["source_path"] == json!(entry))
        .unwrap();
    assert!(default["context"]["literal_range"].is_string());
    assert_eq!(default["context"]["replacement"], "UI/Icon.png");
    fs::write(&entry, schema.replace("ui/icon.png", "UI/Icon.png")).unwrap();
    fs::write(&csv, "id,art\n,\n1,UI/Icon.png\n").unwrap();
    assert!(check_saved_project(&entry, 0).is_empty());
    fs::write(
        &entry,
        schema
            .replace("require_existing: true", "require_existing: false")
            .replace(", require_sidecars: [\"{path}.meta\"]", "")
            .replace("ui/icon.png", "Absent.png"),
    )
    .unwrap();
    assert!(check_saved_project(&entry, 0).is_empty());
}

#[test]
fn saved_rows_report_target_cell_and_enum_without_exporting() {
    use std::fs;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for file in ["ConfigForge.cfs", "Types.yaml"] {
        fs::copy(
            std::path::Path::new("tests/fixtures/editor_project").join(file),
            root.join(file),
        )
        .unwrap();
    }
    fs::write(root.join("items.csv"), "id,state\n,\n2,Bsy\n101,Ready\n").unwrap();
    let issues = check_saved_project(&root.join("ConfigForge.cfs"), 1);
    assert!(
        issues.iter().any(|d| d["target"] == "client"
            && d["location"]["source_row_number"] == 3
            && d["location"]["source_column_number"] == 2
            && d["context"]["replacement"] == "Busy"),
        "{issues:?}"
    );
    assert!(
        issues
            .iter()
            .any(|d| d["location"]["source_row_number"] == 4 && d["location"]["field"] == "id"),
        "{issues:?}"
    );
    assert!(!root.join("out").exists());
}

fn data_index(path: &std::path::Path) -> Value {
    let out = Command::new(assert_cmd::cargo::cargo_bin!("config-forge"))
        .args(["lsp", "--index-data"])
        .arg(path)
        .assert()
        .success();
    let doc: Value = serde_json::from_slice(&out.get_output().stdout).unwrap();
    assert_eq!(doc["schema_version"], 1);
    doc
}

#[test]
fn index_toml_keys_and_enum_values() {
    let doc = data_index(std::path::Path::new(
        "tests/fixtures/standard_project/ConfigForge.toml",
    ));
    assert_eq!(
        doc["shapes"]["structs"]["QuestCost"]["origin_kind"]["default"],
        "1"
    );
    assert!(
        doc["views"][0]["relations"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["struct"] == "QuestCost"
                && r["when"]["value"] == "2"
                && r["target"] == "loot_pools"
                && r["fields"] == json!(["origin_id", "origin_step"]))
    );
    let view = &doc["views"][0];
    let switch = view["bindingPlan"]["switches"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["owner"]["struct"] == "QuestCost" && s["field"] == "origin_kind")
        .unwrap();
    assert_eq!(switch["default"], "1");
    let case = switch["cases"]["2"][0].as_u64().unwrap() as usize;
    assert_eq!(view["relations"][case]["target"], "loot_pools");
    assert!(doc["descriptions"]["items"]["rarity_id"].is_string());
    assert!(
        doc["declarations"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["value"] == "story" && d["description"].is_string())
    );
    assert!(
        doc["declarations"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["value"] == "story"
                && d["type"] == "QuestType"
                && d["range"]["start"]["line"] == 10)
    );
    let view = doc["views"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["name"] == "client")
        .unwrap();
    assert!(view["relations"].as_array().unwrap().contains(&json!({
        "fields":["rarity_id"],"keys":["rarity_id"],"table":"items","target":"rarity_levels"
    })));
}

#[test]
fn index_cells_and_only_verified_asset_candidates() {
    use std::fs;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let entry = root.join("ConfigForge.cfs");
    fs::write(
        &entry,
        r#"import "Types.yaml";
project { name = "Example"; input = "."; }
enum Color { Red, Blue }
assets { require_existing = true; search_paths = [{name=game,root="art"}]; }
asset_kind Icon { search_paths = [game]; require_sidecars = ["{path}.meta"]; }
collection items {
    source csv("items.csv");
    id: u32;
    state: State;
    color: Color;
    @asset_kind(Icon) art: asset;
    @ref(items) parent: u32;
    primary unique index pk(id);
}
"#,
    )
    .unwrap();
    fs::write(root.join("Types.yaml"), "enums:\n  State: [Ready, Busy]\n").unwrap();
    fs::write(
        root.join("items.csv"),
        "id,state,color,art,parent\n,,,,\n1,Busy,Blue,Icon.png,1\n",
    )
    .unwrap();
    fs::create_dir(root.join("art")).unwrap();
    for name in [
        "Icon.png",
        "Icon.png.meta",
        "Bad.png",
        "New.png",
        "New.png.meta",
    ] {
        fs::write(root.join("art").join(name), []).unwrap();
    }
    let doc = data_index(&entry);
    assert_eq!(doc["policies"]["Icon"]["sidecars"], json!(["{path}.meta"]));
    assert_eq!(doc["policies"]["Icon"]["required"], true);
    let policy = &doc["policies"]["Icon"];
    assert_eq!(policy["pathStyle"], "relative");
    assert_eq!(
        policy["roots"][0]["root"],
        json!(root.canonicalize().unwrap().join("art"))
    );
    assert_eq!(policy["baseDirs"], json!([]));
    let values = doc["declarations"].as_array().unwrap();
    assert!(
        values
            .iter()
            .any(|d| d["value"] == "Blue" && d["type"] == "Color")
    );
    assert!(
        values
            .iter()
            .any(|d| d["value"] == "Busy" && d["range"]["start"]["character"] == 17)
    );
    let view = &doc["views"][0];
    assert_eq!(view["relations"][0]["fields"], json!(["parent"]));
    assert_eq!(view["relations"][0]["keys"], json!(["id"]));
    assert!(
        view["rows"][0]["cells"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["type"] == "State"
                && c["column"] == 2
                && c["row"] == 3
                && c["value"] == "Busy")
    );
    let assets = view["assets"]["Icon"].as_object().unwrap();
    assert!(assets.contains_key("Icon.png") && assets.contains_key("New.png"));
    assert!(!assets.contains_key("Bad.png"));

    let schema = fs::read_to_string(&entry)
        .unwrap()
        .replace("art: asset;", "art: list<asset>;");
    fs::write(&entry, schema).unwrap();
    fs::write(
        root.join("items.csv"),
        "id,state,color,art,parent\n,,,,\n1,Busy,Blue,\"[\"\"Icon.png\"\",\"\"Bad.png\"\"]\",1\n",
    )
    .unwrap();
    let issues = check_saved_project(&entry, 1);
    assert!(
        issues
            .iter()
            .any(|d| d.to_string().contains("Bad.png.meta") && d.to_string().contains("art[1]")),
        "{issues:?}"
    );
    fs::write(root.join("art/Bad.png.meta"), []).unwrap();
    assert!(check_saved_project(&entry, 0).is_empty());
}

#[test]
fn data_index_exposes_struct_list_and_discriminator_cases() {
    let doc = data_index(std::path::Path::new(
        "tests/fixtures/editor_navigation/ConfigForge.cfs",
    ));
    assert!(
        doc["properties"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["owner"] == "Recipient"
                && p["value"] == "key"
                && p["range"]["start"]["line"].is_number())
    );
    let literals = doc["literals"].as_array().unwrap();
    assert_eq!(literals.len(), 2);
    for literal in literals {
        assert_eq!(literal["type"], "Destination");
        let r = &literal["range"];
        let text = std::fs::read_to_string(literal["file"].as_str().unwrap()).unwrap();
        let line = text
            .lines()
            .nth(r["start"]["line"].as_u64().unwrap() as usize)
            .unwrap();
        let start = r["start"]["character"].as_u64().unwrap() as usize;
        let end = r["end"]["character"].as_u64().unwrap() as usize;
        assert_eq!(literal["value"], &line[start..end]);
    }
    let shapes = &doc["shapes"];
    assert_eq!(shapes["tables"]["bundles"]["links"]["list"], true);
    assert_eq!(
        shapes["structs"]["Bundle"]["recipients"]["struct"],
        "Recipient"
    );
    assert_eq!(shapes["structs"]["Recipient"]["state"]["type"], "State");
    assert_eq!(shapes["structs"]["Recipient"]["icon"]["kind"], "Icon");
    let view = &doc["views"][0];
    let relations = view["relations"].as_array().unwrap();
    let plan = &view["bindingPlan"];
    let mut routes = plan["direct"].as_array().unwrap().clone();
    for switch in plan["switches"].as_array().unwrap() {
        for ids in switch["cases"].as_object().unwrap().values() {
            routes.extend_from_slice(ids.as_array().unwrap());
        }
    }
    routes.sort_by_key(|i| i.as_u64());
    assert_eq!(
        json!(routes),
        json!((0..relations.len()).collect::<Vec<_>>())
    );
    let unique = relations
        .iter()
        .map(|r| (r["target"].to_string(), r["keys"].to_string()))
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(plan["definitions"].as_array().unwrap().len(), unique.len());

    for (value, target) in [("Item", "items"), ("Link", "links")] {
        assert!(relations.contains(
            &json!({"struct":"Recipient","fields":["key"],"target":target,
            "keys":["id"],"when":{"field":"kind","value":value}})
        ));
    }
    assert!(view["rows"].as_array().unwrap().iter().any(|r| {
        r["table"] == "sheet_bundles"
            && r["cells"]
                .as_array()
                .unwrap()
                .iter()
                .any(|c| c["sheet"] == "Bundles" && c["value"] == "[43,42]")
    }));
}

#[test]
fn saved_nested_errors_identify_each_list_occurrence_and_enum() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let src = std::path::Path::new("tests/fixtures/editor_navigation");
    for file in [
        "ConfigForge.cfs",
        "Types.yaml",
        "links.xlsx",
        "bundles.xlsx",
        "items.csv",
        "uses.csv",
    ] {
        std::fs::copy(src.join(file), root.join(file)).unwrap();
    }
    std::fs::create_dir(root.join("art")).unwrap();
    for file in std::fs::read_dir(src.join("art")).unwrap() {
        let file = file.unwrap();
        std::fs::copy(file.path(), root.join("art").join(file.file_name())).unwrap();
    }
    let csv = std::fs::read_to_string(src.join("bundles.csv"))
        .unwrap()
        .replace("[42,43]", "[49,49]")
        .replace("Busy", "Bsy");
    std::fs::write(root.join("bundles.csv"), csv).unwrap();
    let entry = root.join("ConfigForge.cfs");
    let mut schema = std::fs::read_to_string(&entry).unwrap();
    schema.push_str(
        r#"
collection extra {
    source csv("extra.csv");
    id: u32;
    states: list<State>;
    primary unique index pk(id);
}
"#,
    );
    std::fs::write(entry, schema).unwrap();
    std::fs::write(
        root.join("extra.csv"),
        "id,states\n,\n1,\"[\"\"Ready\"\",\"\"Bsy\"\"]\"\n",
    )
    .unwrap();
    let issues = check_saved_project(&root.join("ConfigForge.cfs"), 1);
    assert!(
        issues.iter().any(|d| d["location"]["field"] == "states[1]"
            && d["location"]["source_column_number"] == 2
            && d["context"]["replacement"] == "Busy"),
        "{issues:?}"
    );
    for path in ["links[0]", "links[1]"] {
        assert!(
            issues.iter().any(|d| d["context"]["element_path"] == path
                && d["location"]["source_column_number"] == 2),
            "{issues:?}"
        );
    }
    assert!(
        issues
            .iter()
            .any(|d| d["location"]["field"] == "payload.recipients[1].state"
                && d["context"]["replacement"] == "Busy"),
        "{issues:?}"
    );
}

#[test]
fn data_rename_follows_shared_sites_but_not_equal_values_in_other_sources() {
    let key = json!(["key", "items", ["locale", "id"], ["zh", "2"], 1]);
    let group = json!({"entry":0,"key":key,"definitions":1,"uses":1});
    let mut params = json!({"selected":[1],"value":"2","groups":[group,group,group],"cells":[
        {"site":0,"roles":[0],"scalar":"uint64"},{"site":1,"roles":[0],"scalar":"uint32"},
        {"site":0,"roles":[1],"scalar":"uint64"},{"site":2,"roles":[1]},
        {"site":3,"roles":[2]},{"site":4,"roles":[2]}]});
    let query = |id, p: &Value| json!({"id":id,"method":"configforge/planDataRename","params":p});
    let mut requests = vec![query(1, &params)];
    params["groups"][1]["entry"] = json!(1);
    requests.push(query(2, &params));
    params["groups"][1]["entry"] = json!(0);
    params["cells"][2]["roles"] = json!([]);
    requests.push(query(3, &params));
    params["cells"][2]["roles"] = json!([20]);
    requests.push(query(4, &params));
    let replies = exchange(requests);
    let result = &replies[0]["result"];
    assert_eq!(result["cells"], json!([0, 1, 2, 3]));
    assert_eq!(result["groups"], json!([0, 1]));
    assert_eq!(result["rule"]["scalars"], json!(["uint32", "uint64"]));
    for reply in &replies[1..] {
        assert_eq!(reply["error"]["code"], -32803);
    }
    let change = |id, next: &str| {
        let mut rule = result["rule"].clone();
        rule["next"] = json!(next);
        json!({"id":id,"method":"configforge/dataRenameKey","params":rule})
    };
    let replies = exchange(vec![
        change(5, "3"),
        change(6, "4294967296"),
        change(7, "03"),
        change(8, "-1"),
    ]);
    assert_eq!(
        replies[0]["result"],
        json!(["key", "items", ["locale", "id"], ["zh", "3"], 1])
    );
    for reply in &replies[1..] {
        assert_eq!(reply["error"]["code"], -32803);
    }
}

#[test]
fn data_rename_respects_asset_aliases_and_enum_identifiers() {
    let mut params = json!({"selected":[0],"value":"Star","groups":[
        {"entry":0,"key":["asset","/art/Star.svg"],"definitions":1,"uses":1}],
        "cells":[{"site":0,"roles":[0]}]});
    let valid = json!({"id":1,"method":"configforge/planDataRename","params":params});
    params["groups"][0]["uses"] = json!(2);
    let alias = json!({"id":2,"method":"configforge/planDataRename","params":params});
    let rename = |id, next: &str| {
        json!({"id":id,"method":"configforge/dataRenameKey",
        "params":{"key":["enum","Mode","Busy"],"value":"Busy","next":next,"scalars":[]}})
    };
    let replies = exchange(vec![
        valid,
        alias,
        rename(3, "状态_2"),
        rename(4, "YES"),
        rename(5, "3x"),
    ]);
    assert_eq!(replies[0]["result"]["kind"], "asset");
    assert_eq!(replies[1]["error"]["code"], -32803);
    assert_eq!(replies[2]["result"], json!(["enum", "Mode", "状态_2"]));
    for reply in &replies[3..] {
        assert_eq!(reply["error"]["code"], -32803);
    }
}

#[test]
fn zed_protocol_and_watcher_negotiation() {
    let replies = session(vec![
        json!({"id":1,"method":"initialize","params":{"initializationOptions":{"configforgeEditorProtocol":2}}}),
        json!({"id":2,"method":"initialize","params":{
            "initializationOptions":{"configforgeEditorProtocol":1,"watchProjectFiles":true},
            "capabilities":{"workspace":{"didChangeWatchedFiles":{"dynamicRegistration":true}}}
        }}),
        json!({"method":"initialized","params":{}}),
        json!({"id":3,"method":"shutdown","params":null}),
        json!({"method":"exit"}),
    ]);
    assert_eq!(replies[0]["error"]["code"], -32602);
    assert_eq!(
        replies[1]["result"]["serverInfo"]["version"],
        env!("CARGO_PKG_VERSION")
    );
    let registration = &replies[2]["params"]["registrations"][0];
    assert_eq!(registration["method"], "workspace/didChangeWatchedFiles");
    assert_eq!(
        registration["registerOptions"]["watchers"]
            .as_array()
            .unwrap()
            .len(),
        4
    );
}

#[test]
fn zed_nested_project_paths_load_only_selected_entries() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let mut messages = vec![
        json!({"id":0,"method":"initialize","params":{"rootUri":file_uri(&root),
            "initializationOptions":{"projectPaths":["one/app.yaml","two/app.yaml","../other.yaml"]}}}),
        json!({"method":"initialized","params":{}}),
    ];
    let source = "imports: ['types.cfs']\nstructs: {Test: {fields: {mode: State}}}";
    for (id, folder) in [(1, "one"), (2, "two"), (3, "three")] {
        let dir = root.join(folder);
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(dir.join("types.cfs"), "enum State { Ready }").unwrap();
        let uri = file_uri(&dir.join("app.yaml"));
        std::fs::write(dir.join("app.yaml"), source).unwrap();
        messages.push(opened(&uri, "yaml", source));
        messages.push(at(&uri, source, "definition", id));
    }
    messages.push(json!({"id":4,"method":"shutdown","params":null}));
    messages.push(json!({"method":"exit"}));
    let replies = session(messages);
    for (id, folder) in [(1, "one"), (2, "two")] {
        assert_eq!(
            answer(&replies, id)["uri"],
            file_uri(&root.join(folder).join("types.cfs"))
        );
    }
    assert!(answer(&replies, 3).is_null());
}

#[test]
fn cfs_list_completion_and_short_fix_use_source_spellings() {
    let text = "enum State { Ready }\nstruct Item { modes: list<";
    let result = exchange(vec![open(text), query(1, "completion", 1, 26)]);
    let labels: Vec<_> = answer(&result, 1)
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["label"].as_str().unwrap())
        .collect();
    assert!(
        labels.contains(&"State") && labels.contains(&"u32"),
        "{labels:?}"
    );
    assert!(!labels.contains(&"list") && !labels.contains(&"uint32"));

    let schema = "collection items { id: u32; primary unique index pk(id); }\ncollection uses { @ref(items) item: string; }";
    let results = exchange(vec![open(schema), actions(URI, 2)]);
    let fix = answer(&results, 2)
        .as_array()
        .unwrap()
        .iter()
        .find(|fix| fix["title"] == "Change source field type to u32")
        .unwrap();
    let fixed = apply_suggestion(schema, fix);
    assert!(fixed.contains("@ref(items) item: u32;"));
    let checked = exchange(vec![open(&fixed)]);
    assert!(last_diagnostics(&checked, URI).is_empty());
}
