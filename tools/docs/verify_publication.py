"""Read-only smoke test of the publicly reachable release after deployment."""
from html.parser import HTMLParser
from io import BytesIO
import json
import re
import sys
from time import sleep
from urllib.request import Request, urlopen
from zipfile import ZipFile

SITE = "https://watsonsong.github.io/ConfigForge/"
REPO = "https://github.com/watsonsong/ConfigForge"


class Page(HTMLParser):
    def __init__(self, data):
        super().__init__()
        self.ids, self.title, self.text = set(), [], []
        self.in_title = False
        self.feed(data.decode("utf-8"))
        self.close()

    def handle_starttag(self, tag, attrs):
        if tag == "title":
            self.in_title = True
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
    with urlopen(Request(url, headers={"User-Agent": "ConfigForge-docs-check"}), timeout=20) as result:
        return result.geturl(), result.read()


def check_page(url, expected, marker, anchor="", get=fetch):
    final, data = get(url)
    if final.rstrip("/") != expected.rstrip("/"):
        raise ValueError(f"{url} landed on {final}, expected {expected}")
    page = Page(data)
    if "ConfigForge" not in "".join(page.title) or marker not in "".join(page.text):
        raise ValueError(f"Unexpected title or missing {marker} on {url}")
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
        for name in [*manifest["readers"], *manifest["projects"], "sword/ConfigForge.cfs", "sword/items.csv"]:
            if not archive.getinfo(prefix + name).file_size:
                raise ValueError("Empty example: " + name)


def verify(tag):
    if not re.fullmatch(r"v\d+\.\d+\.\d+", tag):
        raise ValueError("Expected vX.Y.Z")
    version = tag[1:]
    marker = "ConfigForge " + version
    check_page(SITE, SITE, marker, "lab-sword")
    for lang in ("zh-CN", "en"):
        home = SITE + lang + "/"
        check_page(home, home, marker)
        check_page(home+"quick-start/", home+"quick-start/", marker,
                   "read-back-the-exported-sword" if lang=="en" else "读回刚刚导出的铁剑")
        check_page(home+"errors/", home+"errors/", marker, "fieldrange_violation")
        check_page(home+"cli/", home+"cli/", marker, "--jobs")
        for chapter in ("Editing", "Runtime"):
            url = home + chapter.lower() + "/"
            check_page(url, url, marker)
        prefix = "EN-" if lang == "en" else ""
        wiki = REPO + "/wiki"
        index = wiki + ("/Home-en" if prefix else "")
        check_page(index, index, marker)
        for chapter in ("CLI", "Errors", "Editing", "Runtime", "Parameters"):
            url = wiki + "/" + prefix + chapter
            check_page(url, url, marker, {"CLI": "--jobs", "Parameters": "rootassets"}.get(chapter, ""))
    if not fetch(SITE+"configforge-banner.png")[1].startswith(b"\x89PNG\r\n\x1a\n"):
        raise ValueError("Missing share image")
    check_page(REPO+"/releases/latest", REPO+"/releases/tag/"+tag, tag)
    check_archive(fetch(SITE+"game-systems.zip")[1], version, False)
    check_archive(fetch(f"{REPO}/releases/download/{tag}/config-forge-{version}-examples.zip")[1], version, True)


if __name__ == "__main__":
    for attempt in range(4):
        try:
            verify(sys.argv[1])
            print("Verified deployed pages, Wiki, release and both example manifests")
            break
        except Exception as error:
            if attempt == 3:
                raise
            print(f"Deployment not ready: {error}", flush=True)
            sleep(15 * (attempt + 1))
