"""Fit the stock and the supplier's oversized tires through the shop and draw their measured contact."""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt
from matplotlib.image import imread
import numpy as np

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools"))
from coachworks import prepare  # noqa: E402 (local tools directory)
import keys  # noqa: E402

BIN = os.getenv("BOTTY_SHOP_BIN", str(ROOT / "target/debug/botty-shop"))


def draw_plate(trials):
    fig = plt.figure(figsize=(11.2, 8.5), facecolor="#fbfaf6")
    ink, muted = "#172f38", "#415761"
    fig.text(0.052, 0.914, "Front wheel clearance", size=29, weight="bold", color=ink)
    fig.text(0.055, 0.861, "Panel Van  ·  18° steering lock", size=15, color=muted)
    fig.text(
        0.055,
        0.800,
        "Each car has one tire size on all four wheels; the views show the\n"
        "front-left hub. The section below each view measures the gap above it.",
        size=11.3,
        color=ink,
        linespacing=1.45,
    )

    scene = trials[0][2]
    ax = fig.add_axes([0.65, 0.785, 0.30, 0.19], aspect="equal")
    locator = imread(scene["locator"])
    h, w = locator.shape[:2]
    ax.imshow(locator)
    u, v = scene["hub_uv"]
    x, y = u * w, (1 - v) * h
    ax.scatter(x, y, s=240, facecolor="none", edgecolor="white", linewidth=2.7)
    ax.scatter(x, y, s=230, facecolor="none", edgecolor="#b64516", linewidth=1.4)
    ax.set_axis_off()

    for i, (name, size, scene) in enumerate(trials):
        left = 0.075 + 0.485 * i
        fig.text(left, 0.736, name, size=19, weight="bold", color=ink)
        fig.text(left, 0.700, size, size=12, color=muted)
        detail = fig.add_axes([left, 0.446, 0.40, 0.232])
        detail.imshow(imread(scene["closeup"]))
        detail.set_axis_off()
        ax = fig.add_axes([left, 0.165, 0.40, 0.248], facecolor="white")
        along, body, tire = np.array(scene["profile"]).T
        ax.fill_between(along, body, 600, color="#d2e1e1")
        ax.fill_between(along, 245, tire, color="#526370")
        ax.fill_between(
            along, body, tire, where=tire > body, interpolate=True, color="#e48c54"
        )
        ax.plot(along, body, color="#205866", lw=1.9)
        ax.plot(along, tire, color=ink, lw=1.7)
        ax.text(230, 564, "Arch underside", size=9, color="#205866")
        ax.text(230, 269, "Tire tread", size=9, color="white")
        if i:
            j = np.flatnonzero(along == -100).item()
            ax.text(
                along[j],
                (body[j] + tire[j]) / 2,
                "Overlap",
                ha="center",
                va="center",
                size=9,
                color="#502100",
            )
        center = np.flatnonzero(along == 0).item()
        a, b = body[center], tire[center]
        ax.plot([0, 0], [a, b], color=ink, lw=1.4)
        for h in (a, b):
            ax.plot([-6, 6], [h, h], color=ink, lw=1.6)
        ax.set(
            xlim=(250, -250),
            ylim=(245, 600),
            aspect="equal",
            xticks=[-200, 0, 200],
            yticks=[300, 400, 500, 600],
        )
        ax.tick_params(length=3, colors=muted, labelsize=9)
        ax.spines[["top", "right"]].set_visible(False)
        ax.spines[["left", "bottom"]].set_color("#a9babd")
        ax.set_xlabel("Distance forward of hub (mm)", fontsize=9, color=muted)
        if not i:
            ax.set_ylabel("Height above hub (mm)", fontsize=9, color=muted)
        assert (a > b) == (scene["intersections"] == 0)
        verdict = "clearance" if a > b else "overlap"
        color = "#156652" if a > b else "#a44316"
        fig.text(
            left,
            0.062,
            f"{abs(a - b):.0f} mm {verdict} above hub",
            color=color,
            size=15.5,
            weight="bold",
        )
        count = scene["intersections"]
        fig.text(
            left,
            0.029,
            f"Full 3D check: {count} intersecting triangle pairs",
            color=muted,
            size=10.4,
        )
        print(
            name,
            round(a - b, 1),
            "mm at hub center;",
            count,
            "intersecting triangle pairs",
        )

    fig.savefig(ROOT / "book/src/figures/arch-contact.png", dpi=160)
    plt.close(fig)


VERDICTS = [
    ("✓ Released", "The stock tire clears the wheel arch.", "#156652"),
    ("✗ Rejected", "The supplier's bigger tire cuts into it.", "#a44316"),
]


def draw_hero(trials, path, title=None):
    """The same two staged cars as a landscape verdict, for the README and link cards."""
    fig = plt.figure(figsize=(12.8, 6.4), facecolor="#ffffff")
    ink = "#172f38"
    top = 0.80 if title else 0.97
    if title:
        fig.text(0.05, 0.885, title[0], size=34, weight="bold", color=ink)
        fig.text(0.05, 0.825, title[1], size=17, color="#415761")
    for i, (_, _, scene) in enumerate(trials):
        left = 0.04 + 0.48 * i
        detail = fig.add_axes([left, 0.36, 0.44, top - 0.36])
        detail.imshow(imread(scene["closeup"]))
        detail.set_axis_off()
        # The measured section above the hub: a white gap, or the overlap in orange.
        ax = fig.add_axes([left + 0.06, 0.205, 0.32, 0.13])
        along, body, tire = np.array(scene["profile"]).T
        ax.fill_between(along, body, 600, color="#d2e1e1")
        ax.fill_between(along, 245, tire, color="#526370")
        ax.fill_between(along, body, tire, where=tire > body, interpolate=True, color="#e48c54")
        ax.plot(along, body, color="#205866", lw=1.6)
        ax.set(xlim=(250, -250), ylim=(290, 580))
        ax.set_axis_off()
        c = np.flatnonzero(along == 0).item()
        ax.text(0, (body[c] + tire[c]) / 2, "overlap" if i else "gap", ha="center",
                va="center", size=11, weight="bold", color="#502100" if i else "#205866")
        ax.text(240, 565, "arch", size=10, va="top", color="#205866")
        ax.text(240, 300, "tire", size=10, va="bottom", color="white")
        head, line, color = VERDICTS[i]
        assert (scene["intersections"] > 0) == bool(i)
        fig.text(left + 0.02, 0.10, head, size=24, weight="bold", color=color)
        fig.text(left + 0.02, 0.035, line, size=15, color=ink)
    fig.savefig(path, dpi=100)
    plt.close(fig)


TIRES = [
    ("Stock tire", "Herringbone, stock size", "tire.herringbone@1"),
    ("Oversized tire", "Supplier size, 138 mm taller sidewall", "tire.oversize@1"),
]

keys.isolate()
with tempfile.TemporaryDirectory() as tmp:
    p = Path(tmp) / "garage"
    prepare("panel-van", p)
    keys.trust(p)

    def cli(*args):
        return json.loads(subprocess.check_output([BIN, "--project", p, "--json", *args]))

    trials = []
    for i, (label, size, tire) in enumerate(TIRES):
        corners = [f"Wheel{c}__Tire={tire}" for c in ("FL", "FR", "RL", "RR")]
        c = cli("propose", "panel-van", *sum((["--set", s] for s in corners), []))["candidate"]
        report = cli("inspect-fit", c, "clearance.json")["report"]
        glb = f"car-{i}.glb"
        cli("stage", c, "--to", glb)
        out = p / (str(i) + ".json")
        subprocess.run(
            [
                os.getenv("BLENDER_BIN", "blender"),
                "-b",
                "--factory-startup",
                "--threads",
                "2",
                "--python-exit-code",
                "1",
                "-P",
                ROOT / "tools/coachworks/arch_probe.py",
                "--",
                p / glb,
                out,
                p / f"detail-{i}.png",
                *([p / "locator.png"] if i == 0 else []),
            ],
            check=True,
            stdout=subprocess.DEVNULL,
        )
        scene = json.loads(out.read_text())
        scene["closeup"] = p / f"detail-{i}.png"
        if i == 0:
            scene["locator"] = p / "locator.png"
        assert bool(scene["intersections"]) == bool(i), (label, scene["intersections"])
        assert (report["status"] == "fail") == bool(i)
        # The shop's clearance on the composed GLB and Blender's section agree.
        measured = next(
            f["value"] for f in report["findings"] if f["characteristic"].startswith("Front-left")
        )
        _, arch, crown = next(row for row in scene["profile"] if row[0] == 0)
        assert abs(measured * 1000 - (arch - crown)) < 0.5, (measured, arch, crown)
        trials.append((label, size, scene))
    assert np.isclose(
        trials[0][2]["inner_radius"], trials[1][2]["inner_radius"], atol=1e-6
    )
    draw_plate(trials)
    draw_hero(trials, ROOT / "book/src/figures/fit-verdict.png")
    draw_hero(
        trials,
        ROOT / "target/social-preview.png",
        ("Botty Shop", "Game cars built from versioned parts, inspected before they ship"),
    )
