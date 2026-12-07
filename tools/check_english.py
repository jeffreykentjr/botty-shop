# /// script
# requires-python = ">=3.10"
# dependencies = ["codespell==2.4.1", "markdown-it-py==4.0.0", "mdurl==0.1.2"]
# ///
"""Check American spelling in authored documentation. Run with uv run."""

import argparse
from html.parser import HTMLParser
from importlib.resources import files
import os
from pathlib import Path
import re
import subprocess
import sys

from markdown_it import MarkdownIt


MARKDOWN = MarkdownIt("commonmark", {"html": True}).enable("table")
DOCUMENT_TYPES = {
    ".md",
    ".markdown",
    ".mdown",
    ".mkd",
    ".html",
    ".htm",
    ".txt",
    ".rst",
    ".adoc",
}
# Keep upstream license text verbatim.
NOTICES = {
    "demos/web/RAPIER-LICENSE.txt",
    "demos/web/THREE-LICENSE.txt",
    "geometry/NOTICES.txt",
    "kits/fleet/LICENSE.txt",
    "kits/kenney/LICENSE.txt",
}
# Vendored kits are copied byte for byte from their source revision (see game-dev.lock);
# the showcase site's LICENSES.txt bundles upstream license texts.
VERBATIM = ("demos/showcase/vendor/", "demos/showcase/site/", "demos/showcase/assets/fonts/OFL.txt")
WORDS = re.compile(r"\b[a-z]+\b", re.IGNORECASE | re.ASCII)
URL = re.compile(r"(?:https?|ftp)://[^\s<>]+", re.IGNORECASE)


def spellings():
    source = files("codespell_lib") / "data" / "dictionary_en-GB_to_en-US.txt"
    forms = dict(line.split("->") for line in source.read_text().splitlines())
    # Workshop vocabulary and common variants missing from the pinned dictionary.
    for pair in (
        "tyre tire",
        "tyres tires",
        "kerb curb",
        "kerbs curbs",
        "chequered checkered",
        "centreline centerline",
        "centrelines centerlines",
        "driveable drivable",
        "afterwards afterward",
        "towards toward",
        "artefact artifact",
        "artefacts artifacts",
        "programme program",
        "programmes programs",
        "travelling traveling",
        "travelled traveled",
        "traveller traveler",
        "travellers travelers",
        "theatre theater",
        "theatres theaters",
        "manoeuvre maneuver",
        "manoeuvres maneuvers",
    ):
        british, american = pair.split()
        forms[british] = american
    return forms


class Prose(HTMLParser):
    """Collect visible copy, including accessible labels, with source line numbers."""

    def __init__(self):
        super().__init__()
        self.hidden = []
        self.fragments = []

    def handle_starttag(self, tag, attrs):
        if tag in {"code", "pre", "script", "style"}:
            self.hidden.append(tag)
        if not self.hidden:
            for key, value in attrs:
                if key in {"alt", "title", "aria-label", "placeholder"} and value:
                    self.handle_data(value)

    def handle_endtag(self, tag):
        if self.hidden and tag == self.hidden[-1]:
            self.hidden.pop()

    def handle_data(self, data):
        if not self.hidden:
            for offset, line in enumerate(data.splitlines()):
                self.fragments.append((self.getpos()[0] + offset, line))


def prose(path, source):
    if path.suffix.lower() in {".htm", ".html"}:
        parser = Prose()
        parser.feed(source)
        yield from parser.fragments
    elif path.suffix.lower() in {".md", ".mdown", ".markdown", ".mkd"}:
        for token in MARKDOWN.parse(source):
            if token.type == "inline":
                html = MARKDOWN.renderer.renderInline(
                    token.children, MARKDOWN.options, {}
                )
            elif token.type == "html_block":
                html = token.content
            elif token.type == "fence" and token.info.strip() == "mermaid":
                yield from enumerate(token.content.splitlines(), token.map[0] + 2)
                continue
            else:
                continue
            parser = Prose()
            parser.feed(html)
            for line, value in parser.fragments:
                yield token.map[0] + line, value
    else:
        yield from enumerate(source.splitlines(), 1)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--staged",
        action="store_true",
        help="read changed documents from the Git index",
    )
    staged = parser.parse_args().staged
    root = subprocess.check_output(
        ["git", "rev-parse", "--show-toplevel"], text=True
    ).strip()
    os.chdir(root)
    command = (
        ["diff", "--cached", "--name-only", "--diff-filter=ACMR"]
        if staged
        else ["ls-files", "--cached", "--others", "--exclude-standard"]
    )
    paths = subprocess.check_output(["git", *command, "-z"]).split(b"\0")
    dictionary = spellings()
    failures = 0
    for raw in sorted(set(filter(None, paths))):
        path = Path(os.fsdecode(raw))
        if path.suffix.lower() not in DOCUMENT_TYPES or path.as_posix() in NOTICES:
            continue
        if path.as_posix().startswith(VERBATIM):
            continue
        if staged:
            source = subprocess.check_output(
                ["git", "show", f":{path.as_posix()}"]
            ).decode()
        elif path.is_file():
            source = path.read_text(encoding="utf-8")
        else:
            continue
        for line, value in prose(path, source):
            for word in WORDS.findall(URL.sub("", value)):
                preferred = dictionary.get(word.lower())
                if preferred:
                    print(
                        f"{path}:{line}: use '{preferred}' for '{word}'",
                        file=sys.stderr,
                    )
                    failures += 1
    return int(failures != 0)


if __name__ == "__main__":
    sys.exit(main())
