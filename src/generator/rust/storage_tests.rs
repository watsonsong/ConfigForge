// Copyright (c) 2026 ConfigForge contributors
// SPDX-License-Identifier: Apache-2.0

use super::{LANGUAGE, RustCodeGenerator};
use crate::{
    code_artifact::{CodeGenerator, tests::input_for},
    meta::MetaModel,
};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

fn compile(root: &Path, schema: &str, program: &str, optimize: bool) -> PathBuf {
    let meta = MetaModel::from_toml_str(schema).unwrap();
    let generated = RustCodeGenerator
        .test_files(&input_for(&meta, LANGUAGE))
        .unwrap();
    fs::write(root.join("tables.rs"), &generated[0].content).unwrap();
    fs::write(
        root.join("main.rs"),
        format!("#![allow(dead_code, unused)]\ninclude!(\"tables.rs\");\n{program}"),
    )
    .unwrap();
    let bin = root.join(format!("storage{}", std::env::consts::EXE_SUFFIX));
    let mut rustc = Command::new("rustc");
    if optimize {
        rustc.arg("-O");
    }
    let result = rustc
        .current_dir(root)
        .args(["--edition=2021", "main.rs", "-o"])
        .arg(&bin)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    bin
}

#[test]
fn storage_aliases_preserve_queries_and_reject_bad_keys() {
    let dir = tempfile::tempdir().unwrap();
    let bin = compile(
        dir.path(),
        r#"
[[tables]]
name="items"
sources = [{ path = "items.csv" }]
primary_index="by_id"
fields=[
 {name="id",type="int",required=true},
 {name="pool",type="int",required=true},
 {name="weight",type="uint64",required=true},
]
indexes=[
 {name="by_id",fields=["id"],storage="dense",unique=true,ordered=true},
 {name="by_alias",fields=["id"],storage="dense",unique=true,ordered=true},
 {name="by_hash",fields=["id"],unique=true},
 {name="by_unsigned",fields=["weight"],unique=true,storage="dense"},
 {name="by_pool",fields=["pool"],order_by=["id"]},
 {name="by_linear",fields=["pool"],order_by=["id"],kind="weighted",weight="weight"},
 {name="by_fast",fields=["pool"],order_by=["id"],kind="weighted",weight="weight",storage="prefix_sum"},
 {name="by_copy",fields=["pool"],order_by=["id"],kind="weighted",weight="weight",storage="prefix_sum"},
 {name="by_other",fields=["pool"],order_by=["id"],kind="weighted",weight="pool",storage="prefix_sum"},
 {name="by_filtered",fields=["pool"],order_by=["id"],where={id=1},kind="weighted",weight="weight",storage="prefix_sum"},
 {name="by_original",fields=["pool"],kind="weighted",weight="weight",storage="prefix_sum"},
]
"#,
        r#"
fn main() {
    let row=|id,pool,weight| ItemsRow{id,pool,weight};
    let t=ItemsTable::from_rows(vec![row(1,2,3),row(-2,2,2),row(0,1,1)]).unwrap();
    for i in [i64::MIN,-3,-2,-1,0,1,2,i64::MAX]{
        assert_eq!(t.get_by_id(i),t.get_by_hash(i));
        assert_eq!(t.get_by_alias(i),t.get_by_hash(i));
    }
    assert_eq!(t.first_by_alias().unwrap().id,-2);
    assert_eq!(t.row_handle_by_alias(1),Some(0));
    assert_eq!(t.total_weight_by_copy(2),Some(5));
    assert_eq!(t.total_weight_by_other(2),Some(4));
    assert_eq!(t.total_weight_by_filtered(2),Some(3));
    assert_eq!(t.choose_by_original(2,|_|0).unwrap().id,1);
    assert_eq!(t.choose_by_fast(2,|_|0).unwrap().id,-2);
    for ticket in -1..=5{
        assert_eq!(t.choose_by_linear(2,|_|ticket),t.choose_by_fast(2,|n|{assert_eq!(n,5);ticket}));
        assert_eq!(t.choose_by_fast(2,|_|ticket),t.choose_by_copy(2,|_|ticket));
    }
    assert_eq!(t.choose_unique_by_fast(2,2,|_|0).unwrap().len(),2);
    assert_eq!(t.choose_filtered_by_fast(2,|r|r.id>0,|_|0).unwrap().id,1);
    assert!(t.choose_by_fast(9,|_|panic!()).is_none());
    let empty=ItemsTable::from_rows(vec![]).unwrap();
    assert!(empty.get_by_id(0).is_none());
    assert!(ItemsTable::from_rows(vec![row(1,1,1),row(1,1,2)]).is_err());
    assert!(ItemsTable::from_rows(vec![row(i64::MIN,1,1),row(i64::MAX,1,2)]).is_err());
    assert!(ItemsTable::from_rows(vec![row(1,1,0),row(2,1,u64::MAX)]).is_err());
    for weights in [[0,1],[i64::MAX as u64,i64::MAX as u64-1],[u64::MAX-1,u64::MAX]]{
        let bad=ItemsTable::from_rows(vec![row(i64::MIN,1,weights[0]),row(i64::MIN+1,1,weights[1])]).unwrap();
        assert!(bad.get_by_unsigned(weights[1]).is_some());
        assert!(bad.get_by_unsigned(42).is_none());
        assert!(bad.total_weight_by_fast(1).is_none());
        assert!(bad.choose_by_fast(1,|_|panic!()).is_none());
        assert_eq!(bad.iter_by_fast(1).len(),2);
    }
}
"#,
        false,
    );
    let code = fs::read_to_string(dir.path().join("tables.rs")).unwrap();
    for redundant in [
        "by_alias: (i128",
        "sorted_by_alias: Vec",
        "by_fast: HashMap",
        "by_copy: HashMap",
        "prefix_by_copy: Vec",
    ] {
        assert!(!code.contains(redundant), "{redundant}");
    }
    assert!(Command::new(bin).status().unwrap().success());
}

#[cfg(unix)]
#[test]
#[ignore = "builds optimized Rust, runs million-row cases in individual processes; requires Python 3"]
fn million_row_index_profile() {
    let dir = tempfile::tempdir().unwrap();
    let mut schema = String::new();
    let mut cases = String::new();
    for (name, ids, weighted, extra) in [
        ("Hashing", true, false, None),
        ("Dense", true, false, None),
        ("Linear", false, false, None),
        ("Prefix", false, true, None),
        ("Shared", false, true, Some("pool")),
        ("Separate", false, true, Some("mirror")),
    ] {
        let mut indexes = if ids {
            let storage = if name == "Dense" {
                ",storage='dense'"
            } else {
                ""
            };
            format!("{{name='by_id',fields=['id'],unique=true{storage}}}")
        } else {
            let storage = if weighted {
                ",storage='prefix_sum'"
            } else {
                ""
            };
            format!("{{name='by_pool',fields=['pool'],kind='weighted',weight='weight'{storage}}}")
        };
        if let Some(key) = extra {
            indexes.push_str(&format!(",{{name='by_second',fields=['{key}'],kind='weighted',weight='weight',storage='prefix_sum'}}"));
        }
        let table = name.to_lowercase();
        schema.push_str(&format!(
            r#"
[[tables]]
name="{table}"
sources = [{{ path = "{table}.csv" }}]
fields=[
 {{name="id",type="int",required=true}},
 {{name="pool",type="int",required=true}},
 {{name="mirror",type="int",required=true}},
 {{name="weight",type="int",required=true}}
]
indexes=[{indexes}]
"#
        ));
        let query = if ids {
            "t.get_by_id(black_box(i*7919%N))"
        } else {
            "t.choose_by_pool(black_box(i%1000),|total|black_box(i*7919%total))"
        };
        let count = if ids { 1_000_000 } else { 20_000 };
        let verify = if extra.is_some() {
            "assert_eq!(t.total_weight_by_second(7), t.total_weight_by_pool(7));"
        } else {
            ""
        };
        cases.push_str(&format!(r#"
        "{table}"=>{{
            let rows=(0..N).map(|id|{name}Row{{id,pool:id%1000,mirror:id%1000,weight:1+id%7}}).collect();
            let start=Instant::now();
            let t={name}Table::from_rows(black_box(rows)).unwrap();
            let load=start.elapsed().as_micros();
            {verify}
            let start=Instant::now();
            let mut checksum=0i64;
            for i in 0..{count}i64{{checksum+=black_box({query}.unwrap().id);}}
            println!("{{}} {{}} {{}}",load,start.elapsed().as_micros(),checksum);
            black_box(&t);
        }}
"#));
    }
    let program = format!(
        r#"
use std::{{hint::black_box,time::Instant}};
fn main(){{
    const N:i64=1_000_000;
    match std::env::args().nth(1).unwrap().as_str(){{
        {cases}
        _=>panic!()
    }}
}}
"#
    );
    let bin = compile(dir.path(), &schema, &program, true);
    // Measuring each binary separately excludes rustc and the test runner's high-water mark.
    let result=Command::new("python3").arg("-c").arg(r#"
import os, statistics, sys, tempfile
binary=sys.argv[1]
checks={}
for name in ('hashing','dense','linear','prefix','shared','separate'):
    samples=[]
    for _ in range(5):
        with tempfile.TemporaryFile() as output:
            pid=os.posix_spawn(binary,[binary,name],os.environ,file_actions=[(os.POSIX_SPAWN_DUP2,output.fileno(),1)])
            _,status,usage=os.wait4(pid,0)
            assert status==0
            output.seek(0)
            load,query,checksum=map(int,output.read().split())
            family='id' if name in ('hashing','dense') else 'pool'
            assert checks.setdefault(family,checksum)==checksum and checksum>0
            rss=usage.ru_maxrss*(1 if sys.platform=='darwin' else 1024)
            samples.append((load,query,rss))
    print(name,'median build_us query_us peak_rss_bytes:',*map(statistics.median,zip(*samples)))
"#).arg(bin).status().unwrap();
    assert!(result.success());
}
