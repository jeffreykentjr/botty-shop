"""Print the GitHub release notes for one version: a short lead, then its CHANGELOG.md section.

    python3 scripts/release-notes.py 0.1.0 > notes.md

Fails if the section is missing, empty or still headed "(unreleased)".
"""

from pathlib import Path
import re
import sys

LEAD = """\
**Botty Shop is a command-line tool and MCP server for building video game cars from 3D parts.**

```sh
cargo install botty-shop --locked
```

The [book](https://jeffreykent.dev/docs/botty-shop/) starts with a five-minute demo and a first project."""

version = sys.argv[1]
lines = (Path(__file__).resolve().parents[1] / "CHANGELOG.md").read_text().splitlines()
heading = re.compile(rf"^## \[?v?{re.escape(version)}\]?(\s.*)?$")
start = next((i for i, line in enumerate(lines) if heading.match(line)), None)
if start is None:
    sys.exit(f"CHANGELOG.md has no section for {version}")
if "unreleased" in lines[start].lower():
    sys.exit(f"CHANGELOG.md still marks {version} unreleased: {lines[start]}")
end = next(
    (i for i in range(start + 1, len(lines)) if lines[i].startswith("## ")), len(lines)
)
body = "\n".join(lines[start + 1 : end]).strip()
if not body:
    sys.exit(f"CHANGELOG.md's section for {version} is empty")
print(LEAD)
print()
print(body)
