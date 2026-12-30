# SPDX-License-Identifier: Apache-2.0
"""Exercise the headless engine against fresh CLI outputs and isolated PCKs."""
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
FIXTURES = ROOT / "tests/fixtures"


def probe(work, engine, cli):
    project = work / "game"
    sys.path.insert(0, str(ROOT / "tools/distribution"))
    import runtime_bundle
    from case_bundle import prepare_examples, write_manifest
    version = subprocess.check_output([cli, "--version"], text=True).strip().split()[-1]
    archive = runtime_bundle.build(work, version)
    runtime_bundle.verify(archive, version, work)
    examples = work / "examples"
    prepare_examples(examples)
    write_manifest(examples, version)
    bundle = shutil.make_archive(str(work / "sample"), "zip", examples)
    extracted = work / "extracted"
    shutil.unpack_archive(bundle, extracted)
    subprocess.run([sys.executable, extracted / "cases/godot.py", "--cli", cli,
                    "--runtime", work / archive.stem, "--output", project], check=True)
    shutil.copy(FIXTURES / "godot/main.gd", project)
    shutil.copytree(FIXTURES / "runtime_reader_compliance/payloads", project / "vectors")
    standard = extracted / "standard"
    with (standard / "ConfigForge.toml").open("a", encoding="utf-8") as stream:
        stream.write("""
[[targets]]
name = "policies"
tags = ["client"]
[[targets.exports]]
type = "gdscript"
output = "out/policies"
file_name = "alternative"
[targets.exports.gdscript]
optional_policy = "nullable"
enum_policy = "string"
builtin_policy = "components"
""")
    subprocess.run([cli, "--project", standard / "ConfigForge.toml", "--target", "policies"],
                   check=True, stdout=subprocess.DEVNULL)
    shutil.copy(standard / "out/policies/alternative.gd", project)
    materials = standard / "data/materials.csv"
    materials.write_text(materials.read_text(encoding="utf-8").replace("2001,Iron Ore,2,5,", "2001,Iron Ore,2,6,"), encoding="utf-8")
    subprocess.run([cli, "--project", standard / "ConfigForge.toml", "--target", "client"],
                   check=True, stdout=subprocess.DEVNULL)
    if (standard / "out/client_code/gdscript/game_config.gd").read_bytes() != (project / "game_config.gd").read_bytes():
        raise RuntimeError("Changing a price changed the generated script")
    changed = project / "changed"
    changed.mkdir()
    for folder, ext in (("binary", "bin"), ("json", "json")):
        shutil.copy(standard / "out/client_data" / folder / ("items." + ext), changed)
    for folder, ext in (("binary", "bin"), ("json", "json")):
        if (project / folder / ("items." + ext)).read_bytes() == (changed / ("items." + ext)).read_bytes():
            raise RuntimeError("Price change missing in " + folder)
    for name in ("a", "b"):
        (project / (name + ".gd")).write_text("extends RefCounted\nclass Row:\n    var id: int\n")
    data = work / "data"
    shutil.copytree(FIXTURES / "integer_widths", data, ignore=shutil.ignore_patterns("out"))
    subprocess.run([cli, "--project", data / "ConfigForge.toml", "--target", "client"],
                   check=True, cwd=work, timeout=60, stdout=subprocess.DEVNULL)
    for module in ("wide_text.gd", "wide_native.gd"):
        shutil.copy(data / "out/gdscript" / module, project)
    for ext in ("bin", "json"):
        shutil.copy(data / "out" / ext / ("widths." + ext), project)

    keyword = work / "keyword"
    keyword.mkdir()
    (keyword / "ConfigForge.toml").write_text("""
[project]
name="keywords"
input="."
[[tables]]
name="signal"
sources=[{provider="csv",path="input.csv",header_row=1,data_start_row=2}]
fields=[{name="func",type="int",required=true},{name="var",type="int",required=false}]
indexes=[{name="by_id",fields=["func"],unique=true,primary=true},{name="by_optional",fields=["var"]}]
[[targets]]
name="client"
[[targets.exports]]
type="gdscript"
output="out"
file_name="keywords"
[[targets.exports]]
type="json"
output="out"
[[targets.exports]]
type="bin"
output="out"
""", encoding="utf-8")
    (keyword / "input.csv").write_text("func,var\n42,\n43,0\n", encoding="utf-8")
    subprocess.run([cli, "--project", keyword / "ConfigForge.toml", "--target", "client"],
                   check=True, stdout=subprocess.DEVNULL)
    for filename in ("keywords.gd", "signal.json", "signal.bin"):
        shutil.copy(keyword / "out" / filename, project)
    good = (project / "widths.bin").read_bytes()
    for label, content in {"revision": good[:8] + bytes(8) + good[16:],
                           "short": good[:-1], "trailing": good + bytes(1)}.items():
        (project / label).mkdir()
        (project / label / "widths.bin").write_bytes(content)

    if os.getenv("CONFIG_FORGE_GODOT_BENCH") == "1":
        for count in (10000, 100000):
            csv = data / "widths.csv"
            header, row = (FIXTURES / "integer_widths/widths.csv").read_text().splitlines()
            with csv.open("w") as stream:
                print(header, file=stream)
                for i in range(count):
                    print(str(i) + "," + row.split(",", 1)[1], file=stream)
            subprocess.run([cli, "--project", data / "ConfigForge.toml", "--target", "client"],
                           check=True, stdout=subprocess.DEVNULL)
            dest = project / str(count)
            dest.mkdir()
            for ext in ("json", "bin"):
                shutil.copy(data / "out" / ext / ("widths." + ext), dest)

    def run(*args, code=0, marker=None):
        result = subprocess.run([engine, "--headless", *args], cwd=work,
                                timeout=60, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                                text=True, env=dict(os.environ, HOME=str(work)))
        print(result.stdout)
        if (result.returncode != code or "ERROR:" in result.stdout
                or (marker and result.stdout.splitlines().count(marker) != 1)):
            raise RuntimeError(f"Godot {args} exited {result.returncode}, expected {code} {marker}")

    run("--path", project, "--import")
    run("--path", project, "--quit-after", "10", marker="CF_PROBE_OK")
    if os.getenv("CONFIG_FORGE_GODOT_BENCH") == "1":
        return
    for missing in (False, True):
        if missing:
            (project / "widths.bin").unlink()
        pack = work / ("missing.pck" if missing else "game.pck")
        if os.getenv("CONFIG_FORGE_GODOT_RELEASE") == "1":
            dest = work / ("negative" if missing else "release")
            dest.mkdir()
            binary = dest / "probe.x86_64"
            run("--path", project, "--export-release", "Linux", binary)
            result = subprocess.run([binary, "--headless", "--quit-after", "10"], cwd=dest,
                                    capture_output=True, text=True, timeout=60)
            expected = "CF_PROBE_MISSING" if missing else "CF_PROBE_OK"
            if result.returncode != int(missing) or expected not in result.stdout.splitlines():
                raise RuntimeError((result.stdout, result.stderr))
        run("--path", project, "--export-pack", "Linux", pack)
        run("--main-pack", pack, "--quit-after", "10", code=int(missing),
            marker="CF_PROBE_MISSING" if missing else "CF_PROBE_OK")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(dir=os.getenv("AGENT_WORK")) as folder:
        probe(Path(folder).resolve(), Path(sys.argv[1]).resolve(), (ROOT / "target/debug/config-forge").resolve())
