# SPDX-License-Identifier: Apache-2.0
"""Read real exports from a fresh copy of the packaged standard project."""
import argparse
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

from consumer import read_manifest, verify_runtime


def check(cli, runtime):
    here = Path(__file__).resolve().parent
    version = read_manifest(here.parent)["version"]
    if subprocess.check_output([cli, "--version"], text=True).strip() != f"config-forge {version}":
        raise ValueError("CLI and examples versions differ")
    if runtime:
        verify_runtime(runtime, version)
    source = (runtime or here) / "runtime/python/config_forge_runtime.py"
    if not source.is_file():
        raise ValueError("Missing Python Runtime file")
    with tempfile.TemporaryDirectory() as tmp:
        project = Path(tmp) / "standard"
        shutil.copytree(here.parent / "standard", project,
                        ignore=shutil.ignore_patterns("out", ".configforge"))
        shutil.copyfile(source, project / source.name)
        sys.path[:0] = [str(project), str(project / "out/client_code/python"),
                        str(project / "out/server_code/python")]

        def export():
            subprocess.run([cli, "--project", "ConfigForge.toml", "--target", "client",
                            "--target", "server"], cwd=project, check=True, timeout=120)

        export()
        from config_forge_runtime import FileLoader
        import client_config
        import server_config

        def verify(price):
            for module, path, fmt in ((client_config, "client_data/json", "json"),
                                      (client_config, "client_data/binary", "bin"),
                                      (client_config, "client_data/msgpack", "messagepack"),
                                      (server_config, "server_data/msgpack", "messagepack"),
                                      (server_config, "server_data/binary", "bin")):
                loader = FileLoader(project / "out" / path, fmt)
                for data in (module.GameData.load(loader), module.LazyGameData(loader)):
                    ore = data.items.get_by_id(2001)
                    if (ore.price != price or data.items_rarity(ore).rarity_id != 2
                            or tuple(r.id for r in data.items.get_by_rarity(2)) != (2001, 2002, 3001, 4001)
                            or tuple(r.id for r in data.game_rules_starter_items(data.game_rules)) != (2001, 2002)
                            or data.class_levels.get_by_class_level(1, 2).min_exp != 100):
                        raise ValueError(f"Bad query in {path}")
                    if isinstance(data, module.LazyGameData):
                        data.preload_all()

        verify(5)
        materials = project / "data/materials.csv"
        original = materials.read_bytes()
        for content, price in ((original.replace(b"Iron Ore,2,5,", b"Iron Ore,2,6,"), 6), (original, 5)):
            materials.write_bytes(content)
            export()
            verify(price)
        print("PASS Python client JSON/bin/MessagePack + server bin/MessagePack, eager/lazy, price 5 -> 6 -> 5")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("cli", type=Path)
    parser.add_argument("--runtime", type=Path)
    args = parser.parse_args()
    check(args.cli.resolve(), args.runtime)
