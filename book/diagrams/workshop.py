"""Render the resolver, inspection and release path in the workshop book."""

from pathlib import Path
import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt
from matplotlib.patches import FancyBboxPatch

f, ax = plt.subplots(figsize=(10.5, 4.2), layout="constrained")
paper = "#faf8f1"
ink = "#203d36"
f.patch.set_facecolor(paper)
ax.set(xlim=(-0.1, 10.6), ylim=(0, 5))
ax.axis("off")


def box(x, y, w, title, detail, color="#e0ebe4"):
    ax.add_patch(
        FancyBboxPatch(
            (x, y),
            w,
            1.12,
            boxstyle="round,pad=0.03,rounding_size=0.09",
            fc=color,
            ec="#608074",
            lw=1,
        )
    )
    ax.text(
        x + w / 2,
        y + 0.72,
        title,
        ha="center",
        va="center",
        fontsize=11.5,
        fontweight="bold",
        color=ink,
    )
    ax.text(
        x + w / 2, y + 0.30, detail, ha="center", va="center", fontsize=8.2, color=ink
    )


def edge(a, b):
    ax.annotate(
        "",
        xy=b,
        xytext=a,
        arrowprops={"arrowstyle": "-|>", "lw": 1.4, "color": "#608074"},
    )


box(0, 3.2, 2.2, "Author", "CLI · MCP · Blender")
box(2.8, 3.2, 2.2, "Rust resolver", "revisions and mount frames")
box(5.6, 3.2, 2.1, "Compose GLB", "geometry worker")
box(8.3, 3.2, 2.1, "Inspect and drive", "Three.js · Godot")
box(
    5.15,
    0.60,
    3.0,
    "Release ledger",
    "candidates, review events and release records",
    "#f2dfb6",
)
box(2.40, 0.6, 2.15, "Packaged game", "inventory and observed load")
box(0, 0.6, 1.82, "Saved car", "install history")
edge((2.23, 3.76), (2.75, 3.76))
edge((5.03, 3.76), (5.55, 3.76))
edge((7.73, 3.76), (8.25, 3.76))
edge((6.65, 3.17), (6.65, 1.78))
edge((9.23, 3.16), (7.85, 1.78))
ax.text(6.47, 2.53, "staged GLB", ha="right", fontsize=9.5, color=ink)
ax.text(
    8.98, 2.44, "inspection\nrecord", ha="left", va="center", fontsize=9.5, color=ink
)
edge((5.12, 1.16), (4.61, 1.16))
edge((2.36, 1.16), (1.88, 1.16))
f.savefig(
    Path(__file__).resolve().parents[1] / "src/figures/workshop.png",
    dpi=140,
    bbox_inches="tight",
    pad_inches=0.14,
)
