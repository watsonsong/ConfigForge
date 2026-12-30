# Copyright (c) 2026 ConfigForge contributors
# SPDX-License-Identifier: Apache-2.0
"""Compare GameConfig, paired targets or a generated XLSX on macOS, Linux and Windows."""
import argparse
import hashlib
import json
import os
import platform
from pathlib import Path
import re
import shutil
import tempfile
import time
from zipfile import ZipFile, ZipInfo, ZIP_DEFLATED

from benchmark import DEFAULT_BINARY, data_digest, generate, measure


def make_workbook(root, rows, mixed=False):
    """Stream a deterministic ten-column OOXML sheet without a spreadsheet dependency."""
    data = root / "data"
    data.mkdir()
    names = ["id"] + [f"value{i}" for i in range(1, 10)]
    cfg = ['[project]', 'input = "data"', '[[targets]]', 'name = "bench"']
    for fmt in ("json", "bin", "messagepack"):
        cfg.extend(['[[targets.exports]]', f'type = "{fmt}"', f'output = "out/{fmt}"'])
    cfg.extend(['[[tables]]', 'name = "items"',
                'sources = [{provider = "xlsx", path = "items.xlsx", sheet = "Items", header_row = 1, data_start_row = 2}]'])
    for i, name in enumerate(names):
        kind = {1: "string", 2: "bool", 3: "float", 4: "string", 5: "string"}.get(i, "int") if mixed else "int"
        cfg.extend(['[[tables.fields]]', f'name = "{name}"', f'type = "{kind}"'])
    (root / "ConfigForge.toml").write_text("\n".join(cfg) + "\n")
    ns = "http://schemas.openxmlformats.org"
    sheet = ns + "/spreadsheetml/2006/main"
    rel = ns + "/officeDocument/2006/relationships"
    mime = "application/vnd.openxmlformats-officedocument.spreadsheetml"

    def part(path):
        info = ZipInfo(path)
        info.compress_type = ZIP_DEFLATED
        return info

    def link(kind, target):
        return (f'<Relationships xmlns="{ns}/package/2006/relationships">'
                f'<Relationship Id="rId1" Type="{rel}/{kind}" Target="{target}"/></Relationships>')

    with ZipFile(data / "items.xlsx", "w") as book:
        types = (f'<Override PartName="/xl/sharedStrings.xml" ContentType="{mime}.sharedStrings+xml"/>' if mixed else "")
        book.writestr(part("[Content_Types].xml"),
                      f'<Types xmlns="{ns}/package/2006/content-types">'
                      '<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>'
                      f'<Override PartName="/xl/workbook.xml" ContentType="{mime}.sheet.main+xml"/>'
                      f'<Override PartName="/xl/worksheets/sheet1.xml" ContentType="{mime}.worksheet+xml"/>{types}</Types>')
        book.writestr(part("_rels/.rels"), link("officeDocument", "xl/workbook.xml"))
        rels = link("worksheet", "worksheets/sheet1.xml")
        if mixed:
            rels = rels.replace("</Relationships>", f'<Relationship Id="rId2" Type="{rel}/sharedStrings" Target="sharedStrings.xml"/></Relationships>')
            values = "".join(f"<si><t>道具 {i}</t></si>" for i in range(1024))
            book.writestr(part("xl/sharedStrings.xml"), f'<sst xmlns="{sheet}" uniqueCount="1024">{values}</sst>')
        book.writestr(part("xl/_rels/workbook.xml.rels"), rels)
        book.writestr(part("xl/workbook.xml"), f'<workbook xmlns="{sheet}" xmlns:r="{rel}">'
                      '<sheets><sheet name="Items" sheetId="1" r:id="rId1"/></sheets></workbook>')
        with book.open(part("xl/worksheets/sheet1.xml"), "w") as out:
            out.write(f'<worksheet xmlns="{sheet}"><dimension ref="A1:J{rows+1}"/><sheetData>'.encode())
            header = "".join(f'<c r="{chr(65+i)}1" t="inlineStr"><is><t>{name}</t></is></c>'
                             for i, name in enumerate(names))
            out.write(f'<row r="1">{header}</row>'.encode())
            for n in range(1, rows + 1):
                r = n + 1
                if mixed:
                    cells = (f'<c r="A{r}"><v>{n}</v></c><c r="B{r}" t="s"><v>{n%1024}</v></c>'
                             f'<c r="C{r}" t="b"><v>{n%2}</v></c><c r="D{r}" t="n"><v>{n}.25</v></c>'
                             f'<c r="E{r}" t="inlineStr"><is><t>测试 {n}</t></is></c>'
                             f'<c r="F{r}" t="str"><v>{n:07}</v></c>'
                             f'<c r="G{r}"><f>A{r}+1</f><v>{n+1}</v></c>'
                             f'<c r="H{r}"><v>{-n}</v></c><c r="I{r}"><v>{n*2}</v></c>'
                             f'<c r="J{r}"><v>{n+3}</v></c>')
                else:
                    cells = "".join(f'<c r="{chr(65+i)}{r}"><v>{n+i}</v></c>' for i in range(10))
                out.write(f'<row r="{n+1}">{cells}</row>'.encode())
            out.write(b'</sheetData></worksheet>')


def make_two_sheets(root, rows):
    make_workbook(root, rows, True)
    project = root / "ConfigForge.toml"
    text = project.read_text()
    other = text[text.index("[[tables]]"):]
    project.write_text(text + other.replace('name = "items"', 'name = "other"').replace('sheet = "Items"', 'sheet = "Other"'))
    path = root / "data/items.xlsx"
    changes = {
        "[Content_Types].xml": ("</Types>", '<Override PartName="/xl/worksheets/sheet2.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>'),
        "xl/_rels/workbook.xml.rels": ("</Relationships>", '<Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet2.xml"/>'),
        "xl/workbook.xml": ("</sheets>", '<sheet name="Other" sheetId="2" r:id="rId3"/>'),
    }
    with ZipFile(path) as src, ZipFile(path.with_suffix(".tmp"), "w", compression=ZIP_DEFLATED) as dst:
        for part in src.infolist():
            if part.filename in changes:
                tag, extra = changes[part.filename]
                xml = src.read(part).decode().replace(tag, extra + tag)
                dst.writestr(part, xml)
            else:
                entry = ZipInfo(part.filename, part.date_time)
                entry.compress_type = ZIP_DEFLATED
                with src.open(part.filename) as inp, dst.open(entry, "w") as out:
                    shutil.copyfileobj(inp, out)
        copy = ZipInfo("xl/worksheets/sheet2.xml")
        copy.compress_type = ZIP_DEFLATED
        with src.open("xl/worksheets/sheet1.xml") as inp, dst.open(copy, "w") as out:
            shutil.copyfileobj(inp, out)
    path.with_suffix(".tmp").replace(path)


def make_targets(root, rows, mode, paired, linked=False, catalog_update=False, secondary_update=False):
    """Same CSV and schema, with or without a tag-dependent field."""
    generate(root, "deep", 1, rows, 13, output_format="json")
    project = root / "ConfigForge.toml"
    header, tables = project.read_text().split("[[structs]]", 1)
    project_config, target = header.split("[[targets]]", 1)
    targets = []
    for name in ("server", "client"):
        tags = name if mode == "split" else "common"
        config = target.replace('name = "bench"', f'name = "{name}"\ntags = ["{tags}"]')
        targets.append("[[targets]]" + config.replace("out/json", "Out/" + name))
    if mode == "split":
        tables = tables.replace('name = "weights"', 'name = "weights", export_when = {any = ["server"]}', 1)
    if paired:
        declaration = tables.split("[[tables]]")[1]
        tables += "\n[[tables]]" + declaration.replace("items", "other")
        shutil.copyfile(root / "data/items.csv", root / "data/other.csv")
    if linked:
        tables = tables.replace('name = "id", type = "int"', 'name = "id", type = "int", foreign_key = {target_table = "catalog"}', 1)
        tables += """
[[tables]]
name = "catalog"
sources = [{path = "catalog.csv"}]
fields = [{name = "id", type = "int"}]
primary_index = "by_id"
indexes = [{name = "by_id", fields = ["id"], unique = true}]
"""
        if catalog_update:
            tables = tables.replace('fields = [{name = "id", type = "int"}]',
                                    'fields = [{name = "id", type = "int"}, {name = "label", type = "string"}]')
        if secondary_update:
            tables = tables.replace('fields = ["id"], unique = true}]',
                                    'fields = ["id"], unique = true}, '
                                    '{name = "by_label", fields = ["label"], unique = true}]')
        with (root / "data/catalog.csv").open("w") as stream:
            stream.write("id,label\nID,Label\n" if catalog_update else "id\nID\n")
            for i in range(max(3, rows + 1)):
                label = f"original{i}" if secondary_update else "original"
                stream.write(f"{i},{label}\n" if catalog_update else f"{i}\n")
    project.write_text(project_config + "".join(targets) + "[[structs]]" + tables)


def input_digest(root):
    digest = hashlib.sha256()
    # WindowsPath orders case-insensitively. Hash in the same order on every host.
    files = (p for p in root.rglob("*") if p.is_file())
    for path in sorted(files, key=lambda p: p.relative_to(root).parts):
        digest.update(path.relative_to(root).as_posix().encode())
        digest.update(b"\0")
        with path.open("rb") as stream:
            content = hashlib.sha256()
            for chunk in iter(lambda: stream.read(128 * 1024), b""):
                content.update(chunk)
            digest.update(content.digest())
    return digest.hexdigest()


def copy_inputs(project, root):
    shutil.copyfile(project / "ConfigForge.toml", root / "ConfigForge.toml")
    for name in ("Meta", "Data"):
        shutil.copytree(project / name, root / name, copy_function=shutil.copyfile)


def update_game_copy(root):
    """Edit only the copied workbook. Preserve every other package part."""
    path = root / "Data/Items/Items.xlsm"
    if path.is_symlink() or not path.is_file():
        raise SystemExit("Expected GameConfig Items.xlsm")
    with ZipFile(path) as book, ZipFile(path.with_suffix(".tmp"), "w") as updated:
        for entry in book.infolist():
            data = book.read(entry)
            if entry.filename == "xl/worksheets/sheet1.xml":
                if data.count(b">Copper Key<") != 1:
                    raise SystemExit("Expected one Copper Key cell")
                data = data.replace(b">Copper Key<", b">Silver Key<")
            updated.writestr(entry, data)
    path.with_suffix(".tmp").replace(path)


DOC_INDEXES = ("Docs/server/index.html", "Docs/client/index.html")


def make_docs(root):
    """Exercise the same two HTML metadata bars without private project inputs."""
    project = ['[project]', 'name = "docs"']
    for target in ("server", "client"):
        project.extend(["[[targets]]", f'name = "{target}"', "[[targets.exports]]",
                        'type = "schema_doc"', 'format = "html"', f'output = "Out/Docs/{target}"'])
    project.extend(["[[tables]]", 'name = "items"', 'sources = [{path = "items.csv"}]',
                    'fields = [{name = "id", type = "int"}]'])
    (root / "ConfigForge.toml").write_text("\n".join(project) + "\n")


def document_snapshot(root):
    return {name: (hashlib.sha256((root / "Out" / name).read_bytes()).hexdigest(),
                   (root / "Out" / name).stat().st_mtime_ns) for name in DOC_INDEXES}


def project_snapshot(root):
    files = {}
    for path in sorted((root / "Out").rglob("*")):
        if not path.is_file():
            continue
        name = path.relative_to(root / "Out").as_posix()
        data = path.read_bytes()
        if name in DOC_INDEXES:
            # Ignore only the generation time on these two metadata bars.
            data, count = re.subn(rb'(>Generated</span>: <span class="meta-value">)'
                                  rb'\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ(?=</span>)', rb'\1', data)
            if count != 1:
                raise SystemExit("Unexpected generation timestamp in " + name)
        files[name] = hashlib.sha256(data).hexdigest(), path.stat().st_mtime_ns
    return files


def run(args):
    binaries = [args.baseline_binary.resolve(), args.binary.resolve()]
    hashes = [hashlib.sha256(path.read_bytes()).hexdigest() for path in binaries]
    real = args.game_config is not None
    if real:
        machine = dict(system=platform.system(), release=platform.release(), arch=platform.machine(),
                       cores=os.cpu_count(), memory="peak_working_set" if os.name == "nt" else "peak_rss",
                       timer=time.get_clock_info("perf_counter").implementation)
        fixture = hashlib.sha256()
        for script in (Path(__file__), Path(__file__).with_name("benchmark.py")):
            fixture.update(hashlib.sha256(script.read_bytes()).digest())
        machine["fixture_sha256"] = fixture.hexdigest()
    multi = real or args.docs or bool(args.targets)
    reference = {}
    with tempfile.TemporaryDirectory() as directory:
        source = Path(directory).resolve()
        if real:
            copy_inputs(args.game_config, source)
            original_digest = input_digest(source)
        elif args.docs:
            make_docs(source)
        elif args.targets:
            make_targets(source, args.rows, args.targets, args.target_update, args.linked, args.catalog_update, args.secondary_update)
        elif args.two_sheets:
            make_two_sheets(source, args.rows)
        else:
            make_workbook(source, args.rows, args.mixed_xlsx)
        size = sum(p.stat().st_size for p in source.rglob("*") if p.is_file())
        for sample in range(args.repeat):
            for index in (0, 1) if sample % 2 == 0 else (1, 0):
                with tempfile.TemporaryDirectory() as tmp:
                    root = Path(tmp).resolve() / "project"
                    shutil.copytree(source, root)
                    previous = {}
                    documents = {}
                    for iteration in range(3 if args.game_update or args.target_update else 2 if real or args.docs or args.rebuild else 1):
                        if iteration == 2:
                            if args.catalog_update:
                                path = root / "data/catalog.csv"
                                path.write_bytes(path.read_bytes().replace(b"original", b"updated", 1))
                            elif args.target_update:
                                path = root / "data/items.csv"
                                path.write_bytes(path.read_bytes().replace("基础 1".encode(), b"updated", 1))
                            else:
                                update_game_copy(root)
                        case = "game-config" if real else (f"targets-{args.targets}" if args.targets else "xlsx")
                        if args.docs:
                            case = "docs"
                        if args.two_sheets:
                            case = "two-sheets"
                        if args.linked:
                            case += "-secondary" if args.secondary_update else "-catalog" if args.catalog_update else "-linked"
                        if args.mixed_xlsx:
                            case = "mixed-xlsx"
                        if iteration == 1 and args.cross_second:
                            # Keep the delay outside the measured CLI process.
                            now = time.time()
                            time.sleep(int(now) + 1.01 - now)
                        result = measure(root, binaries[index], case, args.rows, args.jobs,
                                         iteration, 0, all_targets=multi)
                        if multi:
                            files = project_snapshot(root)
                            if args.docs and set(files) != {
                                f"Docs/{target}/{page}.html" for target in ("server", "client")
                                for page in ("index", "items")
                            }:
                                raise SystemExit("Unexpected schema document output set")
                            if real:
                                result["input_sha256"] = original_digest
                                result["machine"] = machine
                            if real or args.docs:
                                current = document_snapshot(root)
                                rewrites = sum(current[k] != v for k, v in documents.items())
                                if previous and any(files[k][0] != previous[k][0] for k in DOC_INDEXES):
                                    raise SystemExit("Document contents changed after a data-only edit")
                                if args.stable_docs and index and rewrites:
                                    raise SystemExit("Unchanged documentation was rewritten")
                                documents = current
                                result.update(document_rewrites=rewrites, cross_second=args.cross_second)
                            if args.targets:
                                names = ("items", "other") if args.target_update else ("items",)
                                if args.linked:
                                    names += ("catalog",)
                                if set(files) != {f"{t}/{n}.json" for t in ("server", "client") for n in names}:
                                    raise SystemExit("Unexpected target output set")
                                same = files["server/items.json"][0] == files["client/items.json"][0]
                                if same != (args.targets == "same"):
                                    raise SystemExit("Target field projection mismatch")
                                result.update(tables=len(names), rows=args.rows, width=13, output_format="json")
                            changed = {k for k, v in files.items() if previous.get(k, v) != v
                                       and k not in DOC_INDEXES}
                            expected = {"client/Content/items.json"} if iteration == 2 else set()
                            if iteration == 2 and args.target_update:
                                table = "catalog" if args.catalog_update else "items"
                                expected = {f"{target}/{table}.json" for target in ("server", "client")}
                                for output in expected:
                                    if b"updated" not in (root / "Out" / output).read_bytes():
                                        raise SystemExit("Edited nested field missing from output")
                            if changed != expected or (previous and previous.keys() != files.keys()):
                                raise SystemExit(f"Unexpected project changes: {changed}")
                            if iteration == 2 and real and b"Silver Key" not in (root / "Out/client/Content/items.json").read_bytes():
                                raise SystemExit("Edited value missing from client data")
                            previous = files
                            content = {k: v[0] for k, v in files.items()}
                            digest = hashlib.sha256(json.dumps(content, sort_keys=True).encode()).hexdigest()
                        else:
                            count = 2 if args.two_sheets else 1
                            digest = data_digest(root, count, "mixed")
                            times = {p.relative_to(root).as_posix(): p.stat().st_mtime_ns
                                     for p in (root / "out").rglob("*") if p.is_file()}
                            if iteration and previous != times:
                                raise SystemExit("Unchanged XLSX outputs were rewritten")
                            previous = times
                            result.update(tables=count, rows=args.rows, width=10, output_format="mixed")
                        if reference.setdefault(iteration == 2, digest) != digest:
                            raise SystemExit("Output paths or contents differ")
                        print(json.dumps(dict(case=case, phase=("new", "rebuild", "updated")[iteration],
                                              sample=sample, iteration=iteration, jobs=args.jobs,
                                              binary_sha256=hashes[index], input_bytes=size,
                                              variant=("baseline", "candidate")[index],
                                              artifacts_sha256=digest, **result)), flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    inputs = parser.add_mutually_exclusive_group(required=True)
    inputs.add_argument("--docs", action="store_true", help="Two synthetic HTML documentation targets")
    inputs.add_argument("--game-config", type=Path, help="GameConfig directory (inputs copied only)")
    inputs.add_argument("--targets", choices=["same", "split"], help="Two targets with identical or distinct tags")
    inputs.add_argument("--two-sheets", action="store_true", help="Two mixed sheets sharing one workbook")
    parser.add_argument("--linked", action="store_true", help="Reference a catalog from nested structs and lists")
    inputs.add_argument("--mixed-xlsx", action="store_true", help="Shared strings, Unicode, boolean, decimal and cached formula cells")
    inputs.add_argument("--xlsx", action="store_true", help="Generate a single numeric sheet")
    parser.add_argument("--secondary-update", action="store_true", help="Change an unused unique index in the referenced catalog")
    parser.add_argument("--catalog-update", action="store_true", help="Edit only a non-key catalog field in the linked pair")
    parser.add_argument("--target-update", action="store_true", help="Edit a nested field in one of two shared tables")
    parser.add_argument("--cross-second", action="store_true", help="Start GameConfig rebuild in a later second")
    parser.add_argument("--stable-docs", action="store_true", help="Check candidate GameConfig index bytes and mtimes")
    parser.add_argument("--game-update", action="store_true", help="Also edit a client field in the copied GameConfig")
    parser.add_argument("--rebuild", action="store_true", help="Repeat synthetic exports and verify unchanged timestamps")
    parser.add_argument("--rows", type=int, default=200000)
    parser.add_argument("--jobs", type=int, default=4)
    parser.add_argument("--repeat", type=int, default=6)
    parser.add_argument("--binary", type=Path, default=DEFAULT_BINARY)
    parser.add_argument("--baseline-binary", type=Path, required=True)
    options = parser.parse_args()
    if options.secondary_update:
        if options.catalog_update:
            parser.error("choose only one edit")
        options.catalog_update = True
    if options.catalog_update:
        if options.target_update:
            parser.error("choose only one edit")
        options.target_update = options.linked = True
    if options.linked and not options.targets:
        parser.error("--linked requires --targets")
    if options.target_update and not options.targets:
        parser.error("--target-update requires --targets")
    if (options.cross_second or options.stable_docs) and not (options.game_config or options.docs):
        parser.error("document checks require --game-config or --docs")
    if options.game_update and not options.game_config:
        parser.error("--game-update requires --game-config")
    if not 1 <= options.rows <= 1048575 or min(options.jobs, options.repeat) <= 0:
        parser.error("use 1..1048575 rows and positive jobs and repeat")
    run(options)
