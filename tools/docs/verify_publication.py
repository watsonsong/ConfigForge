"""Read-only smoke test of the publicly reachable release after deployment."""
import argparse
from html.parser import HTMLParser
from io import BytesIO
import json
import re
import subprocess
from time import sleep
from urllib.parse import unquote, urljoin
from urllib.request import Request, urlopen
from zipfile import ZipFile

SITE = "https://watsonsong.github.io/ConfigForge/"
REPO = "https://github.com/watsonsong/ConfigForge"


class Page(HTMLParser):
    def __init__(self, data):
        super().__init__()
        self.ids, self.title, self.text = set(), [], []
        self.links = set()
        self.in_title = False
        self.feed(data.decode("utf-8"))
        self.close()

    def handle_starttag(self, tag, attrs):
        if tag == "title":
            self.in_title = True
        if tag == "a" and dict(attrs).get("href"):
            self.links.add(dict(attrs)["href"])
        if "id" in dict(attrs):
            self.ids.add(dict(attrs)["id"])

    def handle_endtag(self, tag):
        if tag == "title":
            self.in_title = False

    def handle_data(self, data):
        if self.in_title:
            self.title.append(data)
        self.text.append(data)


def fetch(url):
    try:
        with urlopen(Request(url, headers={"User-Agent": "ConfigForge-docs-check"}), timeout=20) as result:
            return result.geturl(), result.read()
    except OSError as error:
        raise ConnectionError(f"Cannot fetch {url}: {error}") from error


def check_page(url, expected, marker, anchor="", get=fetch, *, link=None):
    final, data = get(url)
    if final.rstrip("/") != expected.rstrip("/"):
        raise ValueError(f"{url} landed on {final}, expected {expected}")
    page = Page(data)
    if "ConfigForge" not in "".join(page.title):
        raise ValueError(f"Unexpected title on {url}")
    if not re.search(re.escape(marker) + r"(?![\d.])", " ".join(page.text)):
        raise ValueError(f"Version mismatch on {url}, expected {marker}")
    if link and link not in {unquote(urljoin(final, href)) for href in page.links}:
        raise ValueError(f"Missing link to {link} on {url}")
    if anchor and anchor not in page.ids and not (url.startswith(REPO+"/wiki/") and "user-content-"+anchor in page.ids):
        raise ValueError(f"Missing #{anchor} on {url}")


def check_archive(data, version, full):
    with ZipFile(BytesIO(data)) as archive:
        prefix = f"config-forge-{version}-examples/" if full else ""
        manifest = json.loads(archive.read(prefix + "examples.json"))
        if manifest["version"] != version or manifest["package"] != ("examples" if full else "game-systems"):
            raise ValueError("Example version or package mismatch")
        for name in ("cases/read_sword.lua", "cases/read_sword.py"):
            if name not in manifest["readers"]:
                raise ValueError("Missing reader in manifest: " + name)
        for name in [*manifest["readers"], *manifest["projects"], "sword/ConfigForge.cfs", "sword/items.csv",
                     "standard/ConfigForge.toml", "standard/Validators.toml",
                     "cases/run.py", "cases/consumer.py", "cases/readers.json", "cases/csharp/Program.cs",
                     "cases/cpp/runtime_check.cpp", "cases/review.lua", "cases/review.py", "cases/review.json"]:
            if not archive.getinfo(prefix + name).file_size:
                raise ValueError("Empty example: " + name)


def check_runtime_archive(data, version):
    prefix = f"config-forge-{version}-runtime/"
    with ZipFile(BytesIO(data)) as archive:
        manifest = json.loads(archive.read(prefix + "runtime.json"))
        if (manifest.get("package") != "runtime" or manifest.get("version") != version or
                manifest.get("runtimeReaderContract") != "1.0"):
            raise ValueError("Runtime version, contract or package mismatch")
        for lang in ("cpp", "csharp"):
            readers = manifest["languages"][lang]
            for fmt in ("bin", "json", "messagepack"):
                folder = prefix + f"runtime/{lang}/{readers[fmt]}/"
                if not any(f.filename.startswith(folder) and f.filename.endswith((".cs", ".hpp"))
                           and f.file_size for f in archive.infolist()):
                    raise ValueError(f"Missing {lang} {fmt} reader")


def rule_links(home, recipes, errors, english):
    recipe = "range" if english else "暴击百分比--range"
    diagnostic = "cf_validation_range_violation"
    return {recipes: (recipe, home + errors + "#" + diagnostic),
            errors: (diagnostic, home + recipes + "#" + recipe)}


def pages(version):
    marker = "ConfigForge " + version
    check_page(SITE, SITE, marker, "lab-sword")
    for lang in ("zh-CN", "en"):
        home = SITE + lang + "/"
        check_page(home, home, marker)
        for chapter, (anchor, link) in rule_links(home, "validation-recipes/", "errors/", lang == "en").items():
            check_page(home + chapter, home + chapter, marker, anchor, link=link)
        for chapter, anchor in {
            "quick-start": "read-back-the-exported-sword" if lang == "en" else "读回刚刚导出的铁剑",
            "cli": "--jobs", "editing": "quest-5001",
            "parameters": "export-json",
            "runtime": "use-the-runtime-package" if lang == "en" else "使用-runtime-包",
        }.items():
            url = home + chapter + "/"
            check_page(url, url, marker, anchor)
    if not fetch(SITE+"configforge-banner.png")[1].startswith(b"\x89PNG\r\n\x1a\n"):
        raise ValueError("Missing share image")
    check_archive(fetch(SITE+"game-systems.zip")[1], version, False)


def wiki(version):
    marker = "ConfigForge " + version
    for prefix in ("", "EN-"):
        base = REPO + "/wiki"
        index = base + ("/Home-en" if prefix else "")
        check_page(index, index, marker)
        home = base + "/" + prefix
        for chapter, (anchor, link) in rule_links(home, "Validation-Recipes", "Errors", bool(prefix)).items():
            check_page(home + chapter, home + chapter, marker, anchor, link=link)
        for chapter in ("CLI", "Editing", "Runtime", "Parameters"):
            url = base + "/" + prefix + chapter
            anchors = {"CLI": "--jobs", "Parameters": "rootassets", "Editing": "quest-5001"}
            check_page(url, url, marker, anchors.get(chapter, ""))


def downloads(version):
    tag = "v" + version
    check_page(REPO+"/releases/latest", REPO+"/releases/tag/"+tag, tag)
    base = f"{REPO}/releases/download/{tag}/config-forge-{version}-"
    check_archive(fetch(base + "examples.zip")[1], version, True)
    check_runtime_archive(fetch(base + "runtime.zip")[1], version)


def preflight():
    # Read-only. An initial deployment may have settings but no public site yet.
    errors = []
    try:
        build = subprocess.check_output(["gh", "api", "repos/watsonsong/ConfigForge/pages",
                                         "--jq", ".build_type"], text=True).strip()
        if build != "workflow":
            errors.append("Select GitHub Actions as the Pages source")
    except (OSError, subprocess.CalledProcessError):
        errors.append("Cannot read Pages settings. Check gh authentication, permissions and Pages setup.")
    try:
        final, _ = fetch(REPO + "/wiki")
        if not final.rstrip("/").startswith(REPO + "/wiki"):
            errors.append(f"Wiki redirected to {final}. Enable and initialize its Home page.")
    except OSError as error:
        errors.append(f"Cannot read Wiki: {error}")
    if errors:
        raise SystemExit("\n".join(errors))
    print("Pages source and Wiki entry checked. Deployment permissions still require CI verification.")


CHANNELS = {"pages": pages, "wiki": wiki, "downloads": downloads}


def verify(tag, channel=None):
    if not re.fullmatch(r"v\d+\.\d+\.\d+", tag):
        raise ValueError("Expected vX.Y.Z")
    for name in [channel] if channel else CHANNELS:
        CHANNELS[name](tag[1:])


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("tag", nargs="?")
    parser.add_argument("--channel", choices=CHANNELS)
    parser.add_argument("--preflight", action="store_true")
    args = parser.parse_args()
    if args.preflight:
        preflight()
        raise SystemExit(0)
    if not args.tag:
        parser.error("Specify a release tag or --preflight")
    for attempt in range(4):
        try:
            verify(args.tag, args.channel)
            print("Verified", args.channel or "pages, Wiki and downloads")
            break
        except Exception as error:
            if attempt == 3:
                raise
            print(f"Deployment not ready: {error}", flush=True)
            sleep(15 * (attempt + 1))
