"""Check the rendered mdBook and the relative links in repository guides."""
from html.parser import HTMLParser
from pathlib import Path
import re
import sys
import tomllib
from urllib.parse import unquote, urlsplit

ROOT = Path(__file__).resolve().parents[1]
SOURCE = ROOT / "docs/src"
BOOK = ROOT / "docs/book"
CONFIG = tomllib.loads((ROOT / "docs/book.toml").read_text())
MOUNT = CONFIG["output"]["html"]["site-url"]


class Page(HTMLParser):
    def __init__(self, html):
        super().__init__()
        self.ids = set()
        self.links = []
        self.feed(html)
        self.close()

    def handle_starttag(self, tag, attrs):
        for key, value in attrs:
            if value and key in ("href", "src"):
                self.links.append(value)
            if value and key == "id":
                self.ids.add(value)


def markdown(path):
    # Repository guides use ATX headings and inline links. The book's own
    # links are checked again after mdBook has expanded and rendered them.
    source = re.sub(r"^(```|~~~).*?^\1", "", path.read_text(), flags=re.M | re.S)
    page = Page(source)
    page.links.extend(re.findall(r"\[[^\]\n]*\]\(([^)\s]+)\)", source))
    for title in re.findall(r"^#+\s+(.+)$", source, flags=re.M):
        page.ids.add(re.sub(r"[^\w -]", "", title.lower()).replace(" ", "-"))
    return page


def target(source, url):
    link = urlsplit(url)
    if link.scheme or link.netloc:
        return None
    path = unquote(link.path)
    if not path:
        return source
    if path.startswith(MOUNT):
        return (BOOK / path[len(MOUNT):]).resolve()
    return (source.parent / path).resolve()


def check():
    if not (BOOK / "index.html").is_file():
        sys.exit("Run mdbook build docs first.")
    errors = set()
    html = {p: Page(p.read_text()) for p in BOOK.rglob("*.html")}
    guides = [*ROOT.glob("*.md"), *ROOT.glob("*/README.md"), *ROOT.glob("docs/*.md")]
    chapters = set(SOURCE.rglob("*.md"))
    pages = {**html, **{p: markdown(p) for p in [*guides, *chapters]}}
    summary = SOURCE / "SUMMARY.md"
    listed = {target(summary, link) for link in pages[summary].links}
    for source in chapters - {summary}:
        if source not in listed:
            errors.add(f"{source.relative_to(ROOT)} is missing from SUMMARY.md")
        if BOOK / source.relative_to(SOURCE).with_suffix(".html") not in html:
            errors.add(f"{source.relative_to(ROOT)} has no rendered chapter")

    assets = set()
    for source, page in pages.items():
        for url in page.links:
            dest = target(source, url)
            if dest is None:
                continue
            location = f"{source.relative_to(ROOT)} -> {url}"
            if not dest.is_relative_to(BOOK if source in html else ROOT) or not dest.exists():
                errors.add(f"Missing or out-of-tree link in {location}")
                continue
            if dest.is_dir() and source in html:
                dest /= "index.html"
                if dest not in html:
                    errors.add(f"Missing index in {location}")
            fragment = unquote(urlsplit(url).fragment)
            if fragment and dest in pages and fragment not in pages[dest].ids:
                errors.add(f"Missing anchor in {location}")
            if dest.suffix.lower() in (".png", ".jpg", ".svg", ".gif"):
                assets.add(dest)
    for path in assets:
        with path.open("rb") as stream:
            header = stream.read(64)
        if not header or header.startswith(b"version https://git-lfs.github.com"):
            errors.add(f"Missing image data in {path.relative_to(ROOT)}. Run git lfs pull.")
        elif path.suffix.lower() == ".gif" and not header.startswith((b"GIF87a", b"GIF89a")):
            errors.add(f"Invalid GIF header in {path.relative_to(ROOT)}")
    for image in (SOURCE / "images").iterdir():
        if image.is_file() and BOOK / "images" / image.name not in assets:
            errors.add(f"Unused manual image {image.name}")
    if errors:
        sys.exit("\n".join(sorted(errors)))
    print(f"Checked {len(chapters)-1} chapters, {len(guides)} repository guides, "
          f"{len(html)} rendered pages and {len(assets)} image files.")


if __name__ == "__main__":
    check()
