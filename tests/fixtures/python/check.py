# SPDX-License-Identifier: Apache-2.0
import json
import struct
from pathlib import Path
import shutil
import subprocess
import sys
from dataclasses import FrozenInstanceError

cli, root = map(Path, sys.argv[1:])
sys.path.insert(0, str(root / "runtime/python"))
from config_forge_runtime import ConfigError, FileLoader, Reader


def export(folder):
    subprocess.run([cli, "--project", "ConfigForge.toml", "--target", "client"],
                   cwd=folder, check=True, stdout=subprocess.DEVNULL)


for folder in ("standard_project", "integer_widths"):
    shutil.copytree(root / "tests/fixtures" / folder, folder,
                    ignore=shutil.ignore_patterns("out", ".configforge"))
    export(folder)

project = Path("standard_project")
generated = project / "out/client_code/python"
sys.path[:0] = [str(generated), "integer_widths/out/python"]
import client_config as cfg
import game_config as widths

record = widths.GameData.load(FileLoader("integer_widths/out/json")).widths.get_by_id(2**32 - 1)
assert record.wide == -(2**63) and record.large == 2**64 - 1
assert record.numbers == (record.large,) and record.extra == 0

loader = FileLoader(project / "out/client_data/json")
data = cfg.GameData.load(loader)
item = data.items.get_by_id(2001)
assert item.price == 5 and item.stack.max_stack == 999
assert data.items.get_by_id(-1) is None
assert data.items.get_by_rarity(-1) == ()
assert [r.id for r in data.items.get_by_rarity(2)] == [2001, 2002, 3001, 4001]
assert data.class_levels.get_by_class_level(1, 2).min_exp == 100
assert data.class_levels.get_by_class_level(True, 2) is None
assert data.items_rarity(item).rarity_id == 2
assert tuple(r.id for r in data.game_rules_starter_items(data.game_rules)) == (2001, 2002)
assert data.game_rules.grid_size == (16, 9)
try:
    item.price = 0
except FrozenInstanceError:
    pass
else:
    raise AssertionError("mutable item")

source = generated / "client_config.py"
before = source.read_bytes()
csv = project / "data/materials.csv"
csv.write_bytes(csv.read_bytes().replace(b"Iron Ore,2,5,", b"Iron Ore,2,6,"))
export(project)
assert source.read_bytes() == before
assert cfg.GameData.load(loader).items.get_by_id(2001).price == 6 and item.price == 5

path = loader.root / "items.json"
original = path.read_bytes()
for case, code in [("missing", "NOT_FOUND"), ("duplicate", "DECODE"), ("bool", "TYPE_MISMATCH")]:
    payload = json.loads(original)
    rows = payload["rows"]
    if case == "duplicate":
        rows.append(rows[0])
    elif case == "missing":
        del rows[0]["price"]
    else:
        rows[0]["price"] = False
    path.write_text(json.dumps(payload), encoding="utf-8")
    try:
        cfg.GameData.load(loader)
    except ConfigError as error:
        assert error.code == "CF_RT_" + code and error.table == "items"
        if case != "duplicate":
            assert error.path == "rows[0].price"
    else:
        raise AssertionError(case)
path.write_bytes(original)
assert cfg.GameData.load(loader).items.get_by_id(2001).price == 6


# The optional composite key points to the preceding row in the same table.
levels = Path("levels")
levels.mkdir()
(levels / "levels.csv").write_text("hero,level,owner,prev,class\nHero,Level,Owner,Previous,Class\n7,1,,,a\n7,2,7,1,b\n")
(levels / "ConfigForge.toml").write_text("""
[project]
input="."
[[tables]]
name="levels"
sources=[{path="levels.csv"}]
primary_index="pk"
fields=[
 {name="hero", type="int", required=true},
 {name="level", type="int", required=true},
 {name="owner", type="int"},
 {name="prev", type="int"},
 {name="class", type="string", required=true}
]
indexes=[{name="pk",fields=["hero","level"],unique=true}]
[[tables.foreign_keys]]
name="previous"
fields=["owner","prev"]
target_table="levels"
target_index="pk"
linked_field="previous"
allow_empty=true
[[targets]]
name="client"
[[targets.exports]]
type="json"
output="json"
[[targets.exports]]
type="messagepack"
output="msgpack"
[[targets.exports]]
type="python"
output="code"
file_name="level_config"
""")
export(levels)
sys.path.insert(0, str(levels / "code"))
import level_config

for directory, fmt in (("json", "json"), ("msgpack", "messagepack")):
    game = level_config.GameData.load(FileLoader(levels / directory, fmt))
    first = game.levels.get_pk(7, 1)
    assert first.class_ == "a" and game.levels_previous(first) is None
    assert game.levels_previous(game.levels.get_pk(7, 2)) is first

samples = FileLoader(root / "tests/fixtures/runtime_reader_compliance/payloads")
reader = Reader(samples, {})
scalar = samples.open("scalar_compat")["rows"][0]
for field, expected in (("enabled_text", True), ("disabled_text", False), ("enabled_bool", True)):
    assert reader._read("scalar_compat", field, scalar[field], "boolean") is expected
for field, kind, code in (("overflow_int", "i64", "DECODE"),
                          ("invalid_bool", "boolean", "DECODE"),
                          ("non_finite_float", "number", "TYPE_MISMATCH")):
    try:
        reader._read("scalar_compat", field, scalar[field], kind)
    except ConfigError as error:
        assert error.path == field and error.code == "CF_RT_" + code
    else:
        raise AssertionError(field)
# Both frontends share the same Meta. No data source is present in this directory.
Path("base.toml").write_bytes(Path("integer_widths/ConfigForge.toml").read_bytes().split(b"[[targets]]")[0])
for ext, declaration in (
    ("cfs", 'import "base.toml"; target client { export python { output = "cfs"; } }'),
    ("yaml", "imports: [base.toml]\ntargets:\n  client:\n    exports: [{type: python, output: yaml}]\n"),
):
    config = Path("project." + ext)
    config.write_text(declaration)
    command = [cli, "--project", config, "--target", "client"]
    subprocess.run(command + ["--dry-run"], check=True, stdout=subprocess.DEVNULL)
    assert not Path(ext).exists()
    subprocess.run(command, check=True, stdout=subprocess.DEVNULL)
    assert (Path(ext) / "game_config.py").read_bytes() == Path("integer_widths/out/python/game_config.py").read_bytes()
print("PASS Python JSON", sys.version)

# Client and server have different projected row layouts.
subprocess.run([cli, "--project", "ConfigForge.toml", "--target", "server"], cwd=project, check=True)
sys.path.insert(0, str(project / "out/server_code/python"))
import server_config as server
from config_forge_runtime import Limits

binary = project / "out/client_data/binary"
server_bin = project / "out/server_data/binary"
assert record == widths.GameData.load(FileLoader("integer_widths/out/bin", "bin")).widths.get_by_id(2**32 - 1)
packed = project / "out/client_data/msgpack"
assert record == widths.GameData.load(FileLoader("integer_widths/out/messagepack", "messagepack")).widths.get_by_id(2**32 - 1)
server_reference = server.GameData.load(FileLoader(server_bin, "bin"))
assert server_reference.items.get_by_id(2001).price == 6
assert "name" not in server.ItemsRow.__annotations__ and "skill" not in server.ItemsRow.__annotations__


class Count(FileLoader):
    def __init__(self, directory, fmt):
        super().__init__(directory, fmt)
        self.calls = []

    def open(self, name):
        self.calls.append(name)
        return super().open(name)


reference = cfg.GameData.load(loader)
for module, directory, fmt in (
        (cfg, loader.root, "json"), (cfg, binary, "bin"), (cfg, packed, "messagepack"),
        (server, server_bin, "bin"), (server, project / "out/server_data/msgpack", "messagepack")):
    counter = Count(directory, fmt)
    lazy = module.LazyGameData(counter)
    assert not counter.calls
    ore = lazy.items.get_by_id(2001)
    assert lazy.items.get_by_id(2001) is ore and counter.calls == ["items"]
    assert lazy.items_rarity(ore).rarity_id == 2
    assert counter.calls == ["items", "rarity_levels"]
    lazy.preload_all()
    lazy.preload_all()
    assert set(counter.calls) == set(module._REVISIONS) and len(counter.calls) == len(set(counter.calls))
    eager = module.GameData.load(FileLoader(directory, fmt))
    for dataset in (eager, lazy):
        assert dataset.items.get_by_id(-1) is None
        assert dataset.items.get_by_rarity(-1) == ()
        assert [r.id for r in dataset.items.get_by_rarity(2)] == [2001, 2002, 3001, 4001]
        assert dataset.class_levels.get_by_class_level(1, 2).min_exp == 100
        assert tuple(r.id for r in dataset.game_rules_starter_items(dataset.game_rules)) == (2001, 2002)
    for name in module.GameData.__annotations__:
        def rows(obj):
            value = getattr(obj, name)
            return getattr(value, "_rows", value)
        assert rows(eager) == rows(lazy)
        assert rows(eager) == rows(reference if module is cfg else server_reference)

item_bin = binary / "items.bin"
good = item_bin.read_bytes()
counter = Count(binary, "bin")
lazy = cfg.LazyGameData(counter)
kept = lazy.rarity_levels
for broken, expected in [(None, "IO"), ((server_bin / "items.bin").read_bytes(), "SCHEMA_MISMATCH"),
                         (good[:8] + bytes(8) + good[16:], "SCHEMA_MISMATCH"),
                         (good[:-1], "DECODE"), (good + b"x", "DECODE"),
                         (good[:16] + b"\x80"*10, "DECODE"), (b"bad", "DECODE")]:
    if broken is None:
        item_bin.unlink()
    else:
        item_bin.write_bytes(broken)
    try:
        lazy.preload_all()
    except ConfigError as exc:
        assert exc.code == "CF_RT_" + expected and exc.table == "items"
    else:
        raise AssertionError(expected)
    assert "items" not in vars(lazy) and lazy.rarity_levels is kept
item_bin.write_bytes(good)
lazy.preload_all()
assert lazy.items.get_by_id(2001).price == 6 and counter.calls.count("items") == 8
try:
    cfg.LazyGameData(FileLoader(binary, "bin", limits=Limits(max_rows=1))).items
except ConfigError as exc:
    assert exc.code == "CF_RT_DECODE"
else:
    raise AssertionError("row limit")
print("PASS CFGB and lazy")

# Exercise the writer's bitmap boundaries using real CFGB, with required fields
# interleaved between optional slots. The last present value is zero.
bitmap = Path("bitmap")
bitmap.mkdir()
declarations = ['[project]', 'input="."']
for size in (7, 8, 9, 255, 256, 257):
    name = f"flags{size}"
    columns = [f"v{i}" for i in range(size)]
    columns.insert(3, "id")
    values = ["1" if key == "id" else "0" if key == f"v{size-1}"
              else "2" if key == "v0" else "" for key in columns]
    (bitmap / f"{name}.csv").write_text(",".join(columns) + "\n" + ",".join(values) + "\n")
    declarations.extend(['[[tables]]', f'name="{name}"',
                         f'sources=[{{path="{name}.csv", header_row=1, data_start_row=2}}]',
                         'primary_index="by_id"', 'indexes=[{name="by_id", fields=["id"], unique=true}]',
                         'fields=['])
    for key in columns:
        declarations.append(f'{{name="{key}", type="int", required={str(key == "id").lower()}}},')
    declarations.append("]")
declarations.extend(['[[targets]]', 'name="client"', '[[targets.exports]]', 'type="bin"',
                     'output="bin"', '[[targets.exports]]', 'type="python"', 'output="code"',
                     'file_name="bitmap_config"'])
(bitmap / "ConfigForge.toml").write_text("\n".join(declarations))
export(bitmap)
sys.path.insert(0, str(bitmap / "code"))
import bitmap_config

flags = bitmap_config.GameData.load(FileLoader(bitmap / "bin", "bin"))
for size in (7, 8, 9, 255, 256, 257):
    row = getattr(flags, f"flags{size}").get_by_id(1)
    assert row.v0 == 2 and row.v1 is None and getattr(row, f"v{size-1}") == 0
print("PASS optional slots")

# Use the public loader, including the on-disk extension and retry path.
probe = Path("test.msgpack")
unpack = FileLoader(".", "messagepack")
for size, marker in ((31, b"\xbf"), (32, b"\xd9\x20"), (255, b"\xd9\xff"),
                     (256, b"\xda\x01\x00"), (65535, b"\xda\xff\xff"),
                     (65536, b"\xdb\x00\x01\x00\x00")):
    probe.write_bytes(marker + b"x" * size)
    assert unpack.open("test") == "x" * size
for tag, width in ((0xdc, 2), (0xdd, 4)):
    probe.write_bytes(bytes([tag]) + (1).to_bytes(width, "big") + b"\xa3" + "矿".encode())
    assert unpack.open("test") == ["矿"]
    probe.write_bytes(bytes([tag + 2]) + (1).to_bytes(width, "big") + b"\xa1x\xcb" + struct.pack(">d", 1.25))
    assert unpack.open("test") == {"x": 1.25}

for payload, code, limits in (
        (b"\x81\x01\xa0", "UNSUPPORTED", Limits()),
        (b"\xc4\x00", "UNSUPPORTED", Limits()),
        (b"\xd4\x00\x00", "UNSUPPORTED", Limits()),
        (b"\xc1", "UNSUPPORTED", Limits()),
        (b"\xcb" + struct.pack(">d", float("inf")), "TYPE_MISMATCH", Limits()),
        (b"\xa1\xff", "DECODE", Limits()),
        (b"\x82\xa1x\xa0\xa1x\xa0", "DECODE", Limits()),
        (b"\xdd\xff\xff\xff\xff", "DECODE", Limits()),
        (b"\xdf\xff\xff\xff\xff", "DECODE", Limits()),
        (b"\xdb\xff\xff\xff\xff", "DECODE", Limits()),
        (b"\x91\x91\xa0", "DECODE", Limits(max_nesting_depth=1)),
        (b"\x91\xa0", "DECODE", Limits(max_messagepack_nodes=1)),
        (b"\x91\xa0", "DECODE", Limits(max_array_length=0)),
        (b"\xa1x", "DECODE", Limits(max_string_bytes=0))):
    probe.write_bytes(payload)
    try:
        FileLoader(".", "messagepack", limits=limits).open("test")
    except ConfigError as exc:
        assert exc.code == "CF_RT_" + code and exc.table == "test"
    else:
        raise AssertionError(payload)

mp_file = packed / "items.msgpack"
good = mp_file.read_bytes()
counter = Count(packed, "messagepack")
lazy = cfg.LazyGameData(counter)
for bad in (good[:-1], good + b"x"):
    mp_file.write_bytes(bad)
    try:
        lazy.items
    except ConfigError as exc:
        assert exc.code == "CF_RT_DECODE" and exc.table == "items"
    else:
        raise AssertionError("corrupted MessagePack")
mp_file.write_bytes(good)
assert lazy.items.get_by_id(2001).price == 6 and counter.calls == ["items"] * 3
print("PASS MessagePack and cross-format queries")
