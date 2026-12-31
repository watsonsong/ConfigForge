// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::{
    CSharpCodeGenerator, CodeGenerator, CppCodeGenerator, CppUnrealCodeGenerator,
    RustCodeGenerator, TypeScriptCodeGenerator, java::JavaCodeGenerator,
};
use crate::{code_artifact::tests::input_for, meta::MetaModel};

// Check the public surface on one schema, including methods that must be absent.
// Lua exports data separately; its runtime counterpart lives in lua/tests.rs.
#[test]
fn index_capabilities_across_code_generators() {
    let meta = MetaModel::from_toml_str(
        r#"
[[tables]]
name="items"
sources = [{ path = "items.csv" }]
primary_index="by_id"
fields=[
 {name="id",type="int",required=true},
 {name="pool",type="int",required=true},
 {name="level",type="int",required=true},
 {name="tags",type="int[]",required=true},
 {name="secret",type="int",required=true,export_when={any=["server"]}}
]
indexes=[
 {name="by_id",fields=["id"],unique=true,storage="dense"},
 {name="by_pair",fields=["pool","id"],unique=true},
 {name="by_level",fields=["level"],ordered=true},
 {name="by_pool",fields=["pool"],kind="weighted",weight="level",storage="prefix_sum",distinct_by=["id"]},
 {name="by_sorted",fields=["pool"],order_by=["id"]},
 {name="by_window",kind="interval",start="id",end="level"},
 {name="by_period",kind="interval",fields=["pool"],start="id",end="level",overlap="allow"},
 {name="by_tag",kind="inverted",fields=["tags"]},
 {name="by_sale",fields=["pool"],where={level=1}},
 {name="by_chance",fields=["pool"],kind="weighted",weight="secret"},
 {name="by_rank",fields=["pool"],order_by=["secret"]},
 {name="by_distinct",fields=["pool"],kind="weighted",weight="level",distinct_by=["secret"]}
]
[[tables]]
name="goods"
sources = [{ path = "goods.csv" }]
fields=[{name="item_id",type="int",required=true,foreign_key={target_table="items",linked_field="item",reverse_field="shop_goods"}}]
indexes=[{name="by_item",fields=["item_id"],unique=true}]
"#,
    ).unwrap();
    let generators: [&dyn CodeGenerator; 9] = [
        &RustCodeGenerator,
        &CppCodeGenerator,
        &CppUnrealCodeGenerator,
        &CSharpCodeGenerator,
        &JavaCodeGenerator,
        &TypeScriptCodeGenerator,
        &super::gdscript::GdScript,
        &super::go::Go,
        &super::python::Python,
    ];
    for generator in generators {
        let lang = generator.language();
        let input = input_for(&meta, lang);
        assert_eq!(
            input.target.options.naming,
            generator.default_naming(),
            "{lang}"
        );
        assert_eq!(
            input.target.options.formatting,
            generator.default_formatting(),
            "{lang}"
        );
        let files = generator
            .test_files(&input)
            .unwrap_or_else(|e| panic!("{lang}: {e:?}"));
        let source = files
            .iter()
            .map(|file| file.content.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        check_matrix(lang);
        let normalized = source.to_ascii_lowercase().replace('_', "");
        let check = |token: &str, expected: bool| {
            assert_eq!(normalized.contains(token), expected, "{lang}: {token}")
        };
        for token in [
            "getbyid(",
            "getbypair(",
            "findbylevel(",
            "findbypool(",
            "findbysorted(",
        ] {
            // Go exports the PascalCase index name directly, without a get/find prefix.
            let method = if lang == "go" {
                token
                    .strip_prefix("get")
                    .or_else(|| token.strip_prefix("find"))
                    .unwrap()
            } else {
                token
            };
            if lang == "python" {
                check(&method.replace("find", "get"), true)
            } else {
                check(method, true)
            }
        }
        for token in ["bychance", "byrank", "bydistinct", "randombywindow("] {
            check(token, false);
        }
        for token in ["lowerboundbylevel(", "upperboundbylevel(", "rangebylevel("] {
            check(
                token,
                !matches!(lang, "typescript" | "gdscript" | "go" | "python"),
            );
        }
        for token in [
            "floorbylevel(",
            "ceilbylevel(",
            "prevbylevel(",
            "nextbylevel(",
            "firstbylevel(",
            "lastbylevel(",
            "rangebysorted(",
            "randombypool(",
            "randombyperiod(",
            "choosebypool(",
            "totalweightbypool(",
            "choosefilteredbypool(",
            "chooseuniquebypool(",
            "matchbywindow(",
            "iteractivebyperiod(",
            "findbytag(",
            "findbysale(",
            "bywindow",
            "byperiod",
            "bytag",
            "bysale",
            "shopgoods",
            "prefixbypool",
        ] {
            check(token, lang == "rust");
        }
        let upper_uses = |operation: &str| {
            source
                .lines()
                .any(|line| line.contains(operation) && line.contains("levelMax"))
        };
        match lang {
            "rust" => assert!(
                source.contains("partition_point(|&i| &self.rows[i].level < &upper)")
                    && source.contains("by_id: (i128, Vec<usize>)")
            ),
            "cpp" => assert!(source.contains("auto end = std::lower_bound(")),
            "cpp_unreal" => assert!(source.contains("End = Algo::UpperBoundBy(")),
            "java" => assert!(upper_uses("int end = upperBoundItemsByLevelEntry(")),
            "csharp" => assert!(upper_uses("var end = ConfigForgeRuntimeReader.UpperBound(")),
            "typescript" | "gdscript" | "go" | "python" => {}
            _ => panic!("unexpected generator {lang}"),
        }
    }
}

// Keep the matrix and the generated API checks in the same backend tests.
// Resolve by header so reordering the generators never reassigns a language.
pub(super) fn check_matrix(lang: &str) {
    let (header, bound, range) = match lang {
        "rust" => ("Rust", "后缀迭代器", "[lo, hi)"),
        "cpp" => ("C++", "行指针", "[lo, hi)"),
        "cpp_unreal" => ("Unreal C++", "行指针", "[lo, hi]"),
        "csharp" => ("C#", "位置", "[lo, hi]"),
        "java" => ("Java", "位置", "[lo, hi]"),
        "typescript" => ("TypeScript", "仅精确", "无"),
        "gdscript" => ("GDScript", "仅精确", "无"),
        "python" => ("Python", "仅精确", "无"),
        "go" => ("Go", "仅精确", "无"),
        "lua" => ("Lua", "仅精确", "无"),
        _ => panic!("missing matrix column for {lang}"),
    };
    let matrix = include_str!("../../docs/Design/04a-index.md");
    let mut lines = matrix
        .lines()
        .skip_while(|line| !line.starts_with("| 查询或声明"));
    let column = lines
        .next()
        .unwrap()
        .split('|')
        .position(|s| s.trim() == header)
        .unwrap();
    let rows = lines
        .skip(1)
        .take_while(|line| line.starts_with('|'))
        .collect::<Vec<_>>();
    let rust = |fallback| if lang == "rust" { "支持" } else { fallback };
    let cases = [
        ("单列或复合键", "支持"),
        ("非唯一精确分组", "支持"),
        ("`ordered` 的 lower", bound),
        ("`ordered` 的 range", range),
        ("floor / ceil", rust("无")),
        ("`order_by`", rust("仅分组")),
        ("非唯一索引等概率随机", rust("无")),
        ("`weighted`", rust("仅分组")),
        ("`interval`", rust("跳过")),
        ("外键 `reverse_field`", rust("无")),
        ("`dense`", rust("默认存储")),
    ];
    assert_eq!(
        rows.len(),
        cases.len(),
        "check newly documented capabilities"
    );
    for (label, expected) in cases {
        let row = rows
            .iter()
            .find(|line| line.split('|').nth(1).unwrap().trim().starts_with(label))
            .unwrap_or_else(|| panic!("missing {label}"));
        assert_eq!(
            row.split('|').nth(column).unwrap().trim(),
            expected,
            "{lang}: {label}"
        );
    }
}
