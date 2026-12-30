"""Check the publication boundary using the same bundler as platform archives."""

import re
import json
import os
from zipfile import ZipFile
from pathlib import Path
import subprocess
import sys
import tempfile
from html.parser import HTMLParser
from urllib.parse import unquote, urljoin, urldefrag
from xml.etree import ElementTree

root = Path(__file__).resolve().parents[2]
os.chdir(root)
sys.path.insert(0, str(root / "tools/distribution"))
from package import bundle_docs, check_manual
from case_bundle import SHARED, FULL_ONLY, READERS
from verify_publication import check_page, rule_links, check_archive, check_runtime_archive
import runtime_bundle

class Page(HTMLParser):
    def __init__(self, file):
        super().__init__()
        self.article, self.shares = None, []
        self.section, self.outgoing = None, {}
        self.peers, self.preview = {}, {}
        self.ids, self.links, self.languages = set(), [], {}
        self.canonical = self.description = self.language = None
        self.feed(file.read_text(encoding="utf8"))

    def handle_endtag(self, tag):
        if tag == "article":
            self.article = None

    def handle_starttag(self, tag, attributes):
        attrs = dict(attributes)
        if tag == "article":
            self.article = attrs.get("data-page")
            self.prefix = attrs.get("id", "") + "-"
        if self.article and tag in ("h2", "h3", "h4", "h5", "h6") and "id" in attrs:
            self.shares.append((self.article, attrs["id"].removeprefix(self.prefix)))
        if tag in ("h1", "h2", "h3", "h4", "h5", "h6"):
            self.section = attrs.get("id")
        if tag == "html":
            self.language = attrs.get("lang")
        if "id" in attrs:
            assert attrs["id"] not in self.ids, attrs["id"]
            self.ids.add(attrs["id"])
            if "data-peer" in attrs:
                self.peers[attrs["id"]] = (attrs.get("data-peer-page"), attrs["data-peer"])
        if tag == "a":
            if "href" in attrs:
                self.links.append(attrs["href"])
                self.outgoing.setdefault(self.section, set()).add(attrs["href"])
        if tag == "meta":
            key = attrs.get("property", attrs.get("name", ""))
            if key.startswith(("og:", "twitter:")):
                self.preview[key] = attrs["content"]
        if tag == "meta" and attrs.get("name") == "description":
            self.description = attrs.get("content")
        if tag == "link" and attrs.get("rel") == "canonical":
            self.canonical = attrs["href"]
        if tag == "link" and "hreflang" in attrs:
            self.languages[attrs["hreflang"]] = attrs["href"]


def check_site(folder, version):
    routes = json.loads(subprocess.check_output(
        ["node", "tools/docs/check-routes.mjs", str(folder.parent / "wiki")], encoding="utf8"))
    expected_commands = routes["commands"]
    site = "https://watsonsong.github.io/ConfigForge/"
    pages = {urljoin(site, f.parent.relative_to(folder).as_posix() + "/"): Page(f)
             for f in folder.rglob("index.html")}
    for (source, section, local), (dest, anchor, target) in routes["edges"]:
        url = site + source
        assert target in pages[site].ids and "#"+target in pages[site].outgoing.get(local, set()), (local, target)
        assert any(unquote(urljoin(url, link)) == site + dest + "#" + anchor
                   for link in pages[url].outgoing.get(section, set())), (url, section, dest, anchor)
    print(f"Verified {len(routes['edges'])} bilingual links across README, Wiki, Pages and the released HTML")
    image = "configforge-banner.png"
    header = (folder / image).read_bytes()[:24]
    assert header.startswith(b"\x89PNG\r\n\x1a\n")
    assert int.from_bytes(header[16:20], "big") == 1280 and int.from_bytes(header[20:24], "big") == 640
    assert pages[site].shares
    for chapter, anchor in pages[site].shares:
        assert anchor in pages[site + chapter].ids, (chapter, anchor)
    locations = ElementTree.parse(folder / "sitemap.xml").findall(".//{*}loc")
    assert {node.text for node in locations} == pages.keys()
    assert len(locations) == len(pages)
    assert (folder / "reader.js").is_file()
    for lang in ("zh-CN", "en"):
        home = site + lang + "/"
        assert {"try-sword", "try-quest", "try-readers"} <= pages[home].ids
        assert any(urljoin(home, link) == site+"game-systems.zip" for link in pages[home].links)
        index = (folder / f"search-{lang}.js").read_text(encoding="utf8")
        rows = json.loads(index.removeprefix("window.configForgeSearch=").removesuffix(";\n"))
        indexed = set()
        for link, title, heading, text, game in rows:
            dest, part = urldefrag(urljoin(site, link))
            assert title and (heading or text) and pages[dest].language == lang, link
            assert not part or unquote(part) in pages[dest].ids, link
            indexed.add(dest)
        assert indexed == {url for url in pages if url.startswith(site + lang + "/")}
        assert any(row[2] == "CF_DATA_INVALID_FOREIGN_KEY" for row in rows)
    with ZipFile(folder / "game-systems.zip") as archive:
        assert archive.testzip() is None
        for ext in ("py", "lua", "json"):
            assert archive.getinfo("cases/review." + ext).file_size
        manifest = json.loads(archive.read("examples.json"))
        assert manifest["version"] == version and manifest["package"] == "game-systems"
        assert manifest["projects"] == list(SHARED)
        for entry in [*manifest["projects"], *manifest["readers"]]:
            assert archive.getinfo(entry).file_size
        for lang in ("en", "zh-CN"):
            quick = site + lang + "/quick-start/"
            assert any(urljoin(quick, link) == site + "game-systems.zip" for link in pages[quick].links)
            assert any(link.endswith("/releases/tag/v" + version) for link in pages[quick].links)
            for chapter in ("quick-start", "runtime", "cli"):
                text = (folder / lang / chapter / "index.html").read_text(encoding="utf8")
                assert "/releases/latest" not in text
            prefix = "EN-" if lang == "en" else ""
            wiki = folder.parent / "wiki"
            editing = (wiki / (prefix + "Editing.md")).read_text(encoding="utf8")
            assert "config-forge refs --project standard/ConfigForge.toml --target client --table items --key 2001" in editing
            intro = (wiki / (prefix + "Quick-Start.md")).read_text(encoding="utf8")
            assert "lua cases/read_sword.lua 15 80" in intro
            for attack in ("15", "16"):
                assert "python3 cases/read_sword.py " + attack in intro
            package = f"/releases/download/v{version}/config-forge-{version}-examples.zip"
            assert package in intro
            cli = (wiki / (prefix+"CLI.md")).read_text(encoding="utf8")
            assert package in cli and "game-systems.zip" not in cli
            commands = re.findall(r"^### config-forge ([a-z]+)$", cli, re.M)
            assert commands and sorted(commands) == sorted(expected_commands)
            for name in commands:
                anchor = "config-forge-" + name
                assert anchor in pages[site + lang + "/cli/"].ids
                assert f"config-forge {name} --help" in cli
        for chapter in ("Tutorial", "Index-Tutorial", "Modeling"):
            lesson = (wiki / ("EN-" + chapter + ".md")).read_text(encoding="utf8")
            assert "Try the interactive lesson" in lesson and "<!-- preview" not in lesson
        for file in ("ConfigForge.toml", "entries.csv", "pools.csv"):
            assert archive.getinfo("cases/coverage/" + file).file_size
        assert archive.getinfo("cases/pool_counts.toml").file_size
        assert archive.read("cases/coverage/entries.csv").decode().strip() in (
            wiki / "EN-Group-Coverage.md").read_text(encoding="utf8")
        cli = (folder.parent / "wiki/EN-CLI.md").read_text(encoding="utf8")
        assert "standard/ConfigForge.toml" in cli and not any(entry in cli for entry in FULL_ONLY)
        config = (folder.parent / "wiki/EN-Configuration.md").read_text(encoding="utf8")
        for entry, args in FULL_ONLY.items():
            assert " ".join(["config-forge", "--project", entry, *args]) in config.splitlines()
            assert entry not in archive.namelist()
        assert "full examples archive" in config
        for name, reader in READERS.items():
            for file in reader["files"]:
                assert archive.getinfo(f"cases/{name}/{file}").file_size
        for lang in ("en", "zh-CN"):
            url = site + lang + "/runtime/"
            assert any(urljoin(url, link) == site + "game-systems.zip" for link in pages[url].links)
            html = (folder / lang / "runtime/index.html").read_text(encoding="utf8")
            for name in READERS:
                command = f"python3 cases/run.py {name} --output demo-{name}"
                assert command in archive.read("cases/README.md").decode(), name
                wiki = folder.parent / "wiki" / ("EN-Runtime.md" if lang == "en" else "Runtime.md")
                body = wiki.read_text(encoding="utf8")
                assert command in body, name
                if name in ("cpp", "csharp"):
                    install = f"python3 cases/run.py {name} --runtime ../sdk --output game-{name}"
                    assert body.count(install) == 1 and "runtime.json" in body
                    assert install in archive.read("cases/README.md").decode()
                assert "PASS " + name in html, name
            for marker in ("PASS csharp", "PASS cpp", "ReferenceEquals", "BinaryFsRuntimeDataLoader"):
                assert marker in html, (url, marker)
        for name in ("inventory", "targets", "leveling", "loot", "quests"):
            assert archive.getinfo(f"cases/{name}.rs").file_size
            for lang in ("en", "zh-CN"):
                url = site + lang + "/" + name + "/"
                assert any(urljoin(url, link) == site + "game-systems.zip" for link in pages[url].links)
    for url, page in pages.items():
        assert page.canonical == url and page.description, url
        meta = page.preview
        assert meta["og:url"] == url and meta["og:description"] == page.description, url
        assert meta["og:title"] and meta["og:image:alt"] and meta["twitter:card"] == "summary_large_image"
        assert meta["og:image"] == meta["twitter:image"] == site + image
        assert meta["og:locale"] == ("en_US" if page.language == "en" else "zh_CN")
        if url != site:
            assert set(page.languages) == {"zh-CN", "en"}
            for lang, other in page.languages.items():
                assert pages[other].language == lang and pages[other].languages == page.languages
                if lang != page.language:
                    for anchor, (chapter, peer) in page.peers.items():
                        dest = urljoin(other, "../"+chapter+"/") if chapter else other
                        back, target = pages[dest].peers[peer]
                        original = urljoin(pages[dest].languages[page.language], "../"+back+"/") if back else pages[dest].languages[page.language]
                        assert (original, target) == (url, anchor), (url, anchor, dest, peer)
        for link in page.links:
            dest, part = urldefrag(urljoin(url, link))
            if dest.startswith(site) and dest != site + "game-systems.zip":
                assert dest in pages and (not part or unquote(part) in pages[dest].ids), (url, link)
    print(f"Verified {len(pages)} canonical URLs, language pairs, anchors and sitemap")


with tempfile.TemporaryDirectory(dir=os.environ.get("AGENT_WORK")) as work:
    tmp = Path(work)
    version = "1.2.3"
    for name in ("README.md", "README.zh-CN.md", "docs/Manual/README.md", "docs/Manual/runtime-integration.md"):
        text = Path(name).read_text(encoding="utf8")
        assert "/actions/workflows/ci.yml" in text and "examples.json" in text, name
        assert "github.io/ConfigForge/game-systems.zip" not in text and "/releases/latest" not in text, name
        assert "status%3Asuccess" in text, name
        if name.startswith("README"):
            assert "tools/distribution/try_sword.py" in text and "docs/Manual/html/index.html" in text
            assert "CF_VALIDATION_RANGE_VIOLATION" in text and "Ctrl/⌘ + K" in text
    raw = Path("docs/Manual/html/index.html").read_text(encoding="utf8")
    assert 'status%3Asuccess" data-download="examples"' in raw and "/releases/latest" not in raw and "game-systems.zip" not in raw
    bundle_docs(tmp, "dev-123456789abc")
    dev = (tmp / "index.html").read_text(encoding="utf8")
    assert "data-download=" not in dev
    if os.environ.get("GITHUB_RUN_ID"):
        assert "/actions/runs/" + os.environ["GITHUB_RUN_ID"] in dev
    assert "/actions/" in dev and "/blob/123456789abc/" in dev
    assert "/releases/latest" not in dev and "game-systems.zip" not in dev
    bundle_docs(tmp, version)
    check_manual(tmp, version)
    manual = tmp / "index.html"
    public = tmp / "preview"
    env = dict(os.environ, DOCS_VERSION=version, DOCS_RELEASE_HTML=str(manual), DOCS_OUTPUT=str(public))
    command = ["node", "tools/docs/render-design.mjs", "--check", "--public"]
    subprocess.run(command, env=env, check=True)
    assert (public / "pages/index.html").read_bytes() == manual.read_bytes()
    released = manual.read_text(encoding="utf8")
    assert "data-download=" not in released
    assert "game-systems.zip" not in released and "/releases/latest" not in released
    assert f"/releases/download/v{version}/config-forge-{version}-examples.zip" in released
    check_site(public / "pages", version)
    # Check the anonymous deployment probes without making network requests.
    site = "https://watsonsong.github.io/ConfigForge/"
    for slug, anchor in [("", "lab-sword"), ("en/", ""), ("zh-CN/", ""),
                         ("en/quick-start/", "read-back-the-exported-sword"),
                         ("zh-CN/quick-start/", "读回刚刚导出的铁剑"),
                         ("en/parameters/", "export-json"), ("zh-CN/parameters/", "export-json"),
                         ("en/validation-recipes/", "range"), ("zh-CN/validation-recipes/", "暴击百分比--range"),
                         ("en/cli/", "--jobs"), ("zh-CN/cli/", "--jobs"),
                         ("en/errors/", "cf_validation_range_violation"), ("zh-CN/errors/", "cf_validation_range_violation")]:
        page = (public / "pages" / slug / "index.html").read_bytes()
        check_page(site+slug, site+slug, "ConfigForge "+version, anchor,
                   get=lambda url: (url, page))
    for lang in ("en", "zh-CN"):
        home = site + lang + "/"
        for chapter, (anchor, link) in rule_links(home, "validation-recipes/", "errors/", lang == "en").items():
            body = (public / "pages" / lang / chapter / "index.html").read_bytes()
            check_page(home+chapter, home+chapter, "ConfigForge "+version, anchor,
                       get=lambda url: (url, body), link=link)
    wiki_cli = "https://github.com/watsonsong/ConfigForge/wiki/CLI"
    sample = b'<title>ConfigForge</title><h3 id="user-content---jobs">--jobs</h3>ConfigForge 1.2.3'
    check_page(wiki_cli, wiki_cli, "ConfigForge "+version, "--jobs", get=lambda url: (url, sample))
    for target, marker, anchor in [(site, version, ""), (site+"en/", "v99.0.0", ""),
                                   (site+"en/", "ConfigForge 1.2", ""), (site+"en/", version, "missing-topic")]:
        try:
            check_page(site+"en/", site+"en/", marker, anchor, get=lambda url: (target, page))
        except ValueError:
            continue
        raise AssertionError("A wrong landing page, version or anchor passed")
    check_archive((public / "pages/game-systems.zip").read_bytes(), version, False)
    sdk = runtime_bundle.build(tmp, version).read_bytes()
    check_runtime_archive(sdk, version)
    for slug, anchor in (("en", "use-the-runtime-package"), ("zh-CN", "使用-runtime-包")):
        url = site + slug + "/runtime/"
        body = (public / "pages" / slug / "runtime/index.html").read_bytes()
        check_page(url, url, "ConfigForge "+version, anchor, get=lambda url: (url, body))
    wiki = public / "wiki"
    base = "https://github.com/watsonsong/ConfigForge/wiki/"
    sidebar = (wiki / "_Sidebar.md").read_text(encoding="utf8")
    for home, prefix in (("Home", ""), ("Home-en", "EN-")):
        body = (wiki / (home + ".md")).read_text(encoding="utf8")
        assert "ConfigForge "+version in body
        assert body.splitlines()[1].startswith("# "), home
        top, tasks, sample, _ = body.split("\n## ", 3)
        assert site + ("en/" if prefix else "zh-CN/") + "#try-sword)" in top
        assert top.count("](") <= 3 and "MessagePack" in top
        install = "choose-a-download" if prefix else "选择下载与安装"
        assert base + prefix + "Quick-Start#" + install + ")" in top
        for route in ("Quick-Start#"+("add-a-column-to-the-sword" if prefix else "给铁剑新增一列"),
                      "Parameters#"+("built-in-validators" if prefix else "内置校验器"),
                      "Parameters#"+("export-types" if prefix else "导出类型")):
            assert base + prefix + route + ")" in tasks, route
        for key in ("CLI", "Errors", "Editing", "Runtime"):
            link = "(" + base + prefix + key + ")"
            assert link in sidebar and link in tasks, link
        readers = ["c-with-json-messagepack-and-binary-files", "c17-with-the-binary-reader"] if prefix else [
            "c-读取三种格式", "c-读取二进制数据"]
        for step in ["Quick-Start#"+("export-and-test-the-limit" if prefix else "用-cfs-导出一把铁剑"),
                     "Editing#quest-5001", *["Runtime#"+reader for reader in readers]]:
            link = "(" + base + prefix + step + ")"
            assert link in sidebar and link in sample, link
            if step.startswith("Runtime"):
                assert link in (wiki / (prefix+"Editing.md")).read_text(encoding="utf8")
        errors = (wiki / (prefix+"Errors.md")).read_text(encoding="utf8")
        codes = re.findall(r"^### (\S+)$", errors, re.M)
        assert codes and re.findall(r"\[`([^`]+)`\]\(" + re.escape(base + prefix + "Errors#"), errors) == codes
        assert base + prefix + "Editing#quest-5001)" in errors
        params = (wiki / (prefix+"Parameters.md")).read_text(encoding="utf8")
        assert "<details>" in params and base + prefix + "Parameters#rootassets)" in params
        for source in wiki.glob("*.md"):
            if source.name.startswith("_") or (source.stem.startswith("EN-") or source.stem=="Home-en") != bool(prefix):
                continue
            footer = source.read_text(encoding="utf8").rsplit("---", 1)[-1]
            assert base + home + ")" in footer, source
            target = re.search(r"\]\((https://watsonsong.github.io/ConfigForge/[^)]+)\)", footer)[1]
            url, anchor = urldefrag(target)
            if anchor:
                assert not prefix and f'id="{anchor}"' in released, source
            else:
                assert url.startswith(site + ("en/" if prefix else "zh-CN/")), source
                assert (public / "pages" / url.removeprefix(site) / "index.html").is_file(), source
    assert "ConfigForge "+version in (wiki / "_Footer.md").read_text(encoding="utf8")
    env["DOCS_VERSION"] = "1.2.4"
    rejected = subprocess.run(command, env=env, capture_output=True)
    assert rejected.returncode and b"differs from tagged manual" in rejected.stderr

    wiki = public / "wiki"
    for source in (manual, wiki / "Runtime.md", public / "pages/zh-CN/runtime/index.html"):
        text = source.read_text(encoding="utf8")
        assert "/blob/v1.2.3/tests/fixtures/standard_project/harness/run.sh" in text
        assert "/tree/v1.2.3/tests/fixtures/standard_project/harness/rust" in text
    for name in ("Index-Cookbook", "Group-Coverage"):
        body = (wiki / (name + ".md")).read_text(encoding="utf8")
        for before in body.split("cargo test --test")[:-1]:
            assert "源码仓库" in before[-120:] and "示例包根目录" not in before[-60:], name
    checkout = tmp / "wiki"
    checkout.mkdir()
    sync = [sys.executable, "tools/docs/sync-wiki.py", str(public / "wiki"), str(checkout)]
    home = checkout / "Home.md"
    home.write_text("Manual page")
    conflict = subprocess.run(sync + ["--dry-run"], capture_output=True, text=True)
    assert conflict.returncode and "conflict (1): Home.md" in conflict.stdout
    assert subprocess.run(sync, capture_output=True).returncode
    assert home.read_text() == "Manual page"
    home.rename(checkout / "Community.md")
    for _ in range(2):
        before = {p.name: p.read_bytes() for p in checkout.iterdir()}
        preview = subprocess.check_output(sync + ["--dry-run"], text=True)
        assert before == {p.name: p.read_bytes() for p in checkout.iterdir()}
        assert ("Old.md" if "Old.md" in before else "Home.md") in preview
        subprocess.run(sync, check=True, capture_output=True)
        assert subprocess.check_output(sync + ["--dry-run"], text=True).count("(0)") == 4
        assert (checkout / "Community.md").read_text() == "Manual page"
        assert "Quick-Start" in home.read_text()
        assert "1.2.3" in (checkout / "_Footer.md").read_text()
        lessons = re.findall(r'id="lab-([a-z-]+)" class="lesson"', manual.read_text())
        labs = [key for page in checkout.glob("*.md")
                for key in re.findall(r"\[动手实验\]\([^)]*#lab-([a-z-]+)\)", page.read_text())]
        assert lessons and sorted(labs) == sorted(lessons)
        assert not (checkout / "Old.md").exists()
        (checkout / "Old.md").write_bytes(home.read_bytes())
print("Verified release parity, version rejection and repeatable Wiki sync")
