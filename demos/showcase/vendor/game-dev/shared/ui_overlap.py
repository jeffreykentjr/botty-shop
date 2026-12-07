"""The one UI-overlap rule, shared by the harness overlap grader and the critic's claim verifier.

Two rows of a sceneReport().ui list may overlap when
  - one is an ancestor of the other through `parent` (a panel holds its label, at any depth), or
  - one names the other in `allow_overlap` (a list of ids), or sets `allow_overlap: true` (any row).
Two rectangles overlap when they share more than TOLERANCE CSS pixels in both directions.
"""
from __future__ import annotations

TOLERANCE = 1.0   # CSS pixels of touching that do not count


def intersects(a, b, tolerance: float = TOLERANCE) -> bool:
    width = min(a[0] + a[2], b[0] + b[2]) - max(a[0], b[0])
    height = min(a[1] + a[3], b[1] + b[3]) - max(a[1], b[1])
    return width > tolerance and height > tolerance


def ancestors(rows, name):
    """Ids above `name` in the parent chain, nearest first."""
    parents = {row.get("id"): row.get("parent") for row in rows}
    seen = set()
    while parents.get(name) and name not in seen:
        seen.add(name)
        name = parents[name]
        yield name


def allows(row, other_id) -> bool:
    allowed = row.get("allow_overlap")
    if allowed is True:
        return True
    return isinstance(allowed, list) and other_id in allowed


def excused(rows, a, b) -> bool:
    if b.get("id") in ancestors(rows, a.get("id")) or a.get("id") in ancestors(rows, b.get("id")):
        return True
    return allows(a, b.get("id")) or allows(b, a.get("id"))


def overlaps(rows, tolerance: float = TOLERANCE) -> list[tuple[dict, dict]]:
    """Every pair of rows that overlaps and is not excused, in list order."""
    return [(a, b) for index, a in enumerate(rows) for b in rows[index + 1:]
            if intersects(a["rect"], b["rect"], tolerance) and not excused(rows, a, b)]
