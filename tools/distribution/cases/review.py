"""Change one quest cost and verify its provenance, semantic diff and Lua output."""
import csv
import hashlib
import json
from pathlib import Path
import shutil
import subprocess

HERE = Path(__file__).resolve().parent


def snapshot_project(work):
    # Snapshots need stable keys. Reuse the surname index only in the review view.
    meta = work / "review-meta"
    shutil.copytree(work / "meta", meta)
    tables = (meta / "characters.toml").read_text(encoding="utf-8").split("[[tables]]")
    surname = next(t for t in tables if 'name = "character_surnames"' in t)
    index = surname[surname.index("[[tables.indexes]]"):]
    for i, table in enumerate(tables):
        if any(f'name = "character_{sex}_given_names"' in table for sex in ("male", "female")):
            tables[i] = table.replace('kind = "collection"', 'kind = "collection"\nprimary_index = "by_value"', 1) + "\n" + index
    (meta / "characters.toml").write_text("[[tables]]".join(tables), encoding="utf-8")
    project = (work / "ConfigForge.toml").read_text(encoding="utf-8")
    (work / "Review.toml").write_text(project.replace('"meta/', '"review-meta/'), encoding="utf-8")


def runtime_files(work):
    # Reports and code are separate from the data loaded by the game.
    out = work / "out"
    return {p.relative_to(out).as_posix(): (hashlib.sha256(p.read_bytes()).hexdigest(), p.stat().st_mtime_ns)
            for folder in ("client_data", "client_lua") for p in (out / folder).rglob("*") if p.is_file()}


def review(work, binary, lua):
    commands = json.loads((HERE / "review.json").read_text(encoding="utf-8"))

    def run(step, output=None, failure=False):
        result = subprocess.run([binary, *commands[step].split()], cwd=work, capture_output=True, encoding="utf-8")
        if result.returncode != int(failure):
            raise RuntimeError(f"{step}: exit {result.returncode}: {result.stderr}")
        if output:
            report = result.stderr if failure else result.stdout
            (work / output).write_text(report, encoding="utf-8")
            return json.loads(report)

    snapshot_project(work)
    run("snapshot", "before.json")
    run("build")
    baseline = runtime_files(work)
    field = "costs[0].item_id"
    for target, count in (("client", 4), ("server", 3)):
        refs = run(target, target + ".json")["references"]
        locations = {r["record_key"]: r["location"] for r in refs if r["location"]["field"] == field}
        location = locations["quest_id=5001"]
        if (len(refs) != count or ("quest_id=5002" in locations) != (target == "client")
                or location["source_path"] != "quests.csv" or location["source_row_number"] != 3):
            raise RuntimeError(f"Unexpected {target} references: {refs}")
        if target == "server":
            server_keys = sorted(r["record_key"] for r in refs)
        print(f"{target}: {count} direct references")
    edges = run("impact", "impact.json")["impact"]["references"]
    indirect = [r["record"]["key"] for r in edges if r["depth"] == 2 and r["record"]["table"] == "quests"]
    if sorted(indirect) != [["5002"], ["5003"]]:
        raise RuntimeError(f"Unexpected dependent quests: {indirect}")

    print("depth 2: quests 5002, 5003")
    path = work / "data/quests.csv"
    shutil.copyfile(path, work / "quests-before.csv")
    with path.open(encoding="utf-8", newline="") as f:
        rows = list(csv.reader(f))
    column = rows[0].index("costs")
    costs = json.loads(rows[2][column])
    if rows[2][rows[0].index("quest_id")] != "5001" or costs[0]["item_id"] != 2001:
        raise RuntimeError("Expected quest 5001 to consume Iron Ore")
    # Preserve CSV quoting, line endings and all unrelated cells byte for byte.
    lines = path.read_bytes().splitlines(keepends=True)
    original = lines[2]
    cell = rows[2][column].replace('"', '""').encode()
    if original.count(cell) != 1:
        raise RuntimeError("Expected one JSON costs cell on line 3")
    for item in (404, 2003):
        costs[0]["item_id"] = item
        value = json.dumps(costs, separators=(",", ":"), ensure_ascii=False).replace('"', '""').encode()
        lines[2] = original.replace(cell, value)
        path.write_bytes(b"".join(lines))
        if item == 404:
            errors = run("check", "failure.json", failure=True)["diagnostics"]
            failure = next((d for d in errors if d["code"] == "CF_VALIDATION_FOREIGN_KEY" and d["record_key"] == "quest_id=5001"
                       and d["current_value"] == "404" and d["location"]["field"] == field
                       and d["location"]["source_path"] == "quests.csv"
                       and d["location"]["source_row_number"] == 3), None)
            if failure is None:
                raise RuntimeError(errors)
            if runtime_files(work) != baseline:
                raise RuntimeError("Failed preview modified shipped data")
            print(f"quests.csv:3 {field} = 404 → CF_VALIDATION_FOREIGN_KEY")
        else:
            run("check")
    run("snapshot", "after.json")
    changes = run("diff", "diff.json")["changes"]
    if (len(changes) != 1 or changes[0]["record"] != {"table": "quests", "key": ["5001"]}
            or changes[0]["fields"] != [{"path": field, "kind": "modified", "before": "2001", "after": "2003"}]):
        raise RuntimeError(changes)
    print(f"quests 5001 {field}: 2001 → 2003", flush=True)
    run("build")
    repaired = runtime_files(work)
    if baseline.keys() != repaired.keys():
        raise RuntimeError("Unexpected runtime file set after repair")
    changed = sorted(name for name in baseline if baseline[name][0] != repaired[name][0])
    if not changed or any(baseline[name] != repaired[name] for name in baseline if name not in changed):
        raise RuntimeError("Expected quest updates without rewriting unchanged data")
    print(f"Runtime files: {len(changed)} changed, {len(baseline)-len(changed)} unchanged")
    shutil.copyfile(HERE / "review.lua", work / "review.lua")
    result = subprocess.check_output([lua, "review.lua"], cwd=work, encoding="utf-8").strip()
    print(result)
    summary = dict(serverKeys=server_keys, dependents=sorted(key[0] for key in indirect),
                   code=failure["code"], invalid=failure["current_value"], quest=changes[0]["record"]["key"][0],
                   change=changes[0]["fields"][0],
                   changed=changed, unchanged=len(baseline)-len(changed), runtime=result.split("\t"))
    (work / "review-result.json").write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8")
    print("PASS review")
