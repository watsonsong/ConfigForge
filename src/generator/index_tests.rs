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
source="items.csv"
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
source="goods.csv"
fields=[{name="item_id",type="int",required=true,foreign_key={target_table="items",linked_field="item",reverse_field="shop_goods"}}]
indexes=[{name="by_item",fields=["item_id"],unique=true}]
"#,
    ).unwrap();
    let generators: [&dyn CodeGenerator; 6] = [
        &RustCodeGenerator,
        &CppCodeGenerator,
        &CppUnrealCodeGenerator,
        &CSharpCodeGenerator,
        &JavaCodeGenerator,
        &TypeScriptCodeGenerator,
    ];
    for generator in generators {
        let lang = generator.language();
        let input = input_for(&meta, lang);
        let files = generator
            .generate(&input)
            .unwrap_or_else(|e| panic!("{lang}: {e:?}"));
        let source = files
            .iter()
            .map(|file| file.content.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        let matrix = include_str!("../../Documentation/Design/04a-index.md");
        let column = generators
            .iter()
            .position(|g| g.language() == lang)
            .unwrap()
            + 2;
        let cell = |prefix: &str| {
            matrix
                .lines()
                .find(|line| line.starts_with(prefix))
                .unwrap()
                .split('|')
                .nth(column)
                .unwrap()
                .trim()
        };
        assert_eq!(
            cell("| `weighted` 总权重"),
            if lang == "rust" {
                "支持"
            } else {
                "仅分组"
            }
        );
        assert_eq!(
            cell("| `interval` 区间"),
            if lang == "rust" { "支持" } else { "跳过" }
        );
        assert_eq!(
            cell("| `ordered` 的 range"),
            match lang {
                "rust" | "cpp" => "[lo, hi)",
                "typescript" => "无",
                _ => "[lo, hi]",
            }
        );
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
            check(token, true);
        }
        for token in ["bychance", "byrank", "bydistinct"] {
            check(token, false);
        }
        for token in ["lowerboundbylevel(", "upperboundbylevel(", "rangebylevel("] {
            check(token, lang != "typescript");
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
            "typescript" => {}
            _ => panic!("unexpected generator {lang}"),
        }
    }
}
