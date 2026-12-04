"""Export stock and oversized tires through the shop and draw their measured intersections."""

import hashlib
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

BIN = os.getenv("BOTTY_SHOP_BIN", str(ROOT / "target/debug/botty-shop"))


def draw_plate(trials):
    fig = plt.figure(figsize=(11.2, 8.5), facecolor="#fbfaf6")
    ink, muted = "#172f38", "#415761"
    fig.text(0.052, 0.914, "Front wheel clearance", size=29, weight="bold", color=ink)
    fig.text(0.055, 0.861, "Panel Van  ·  18° steering lock", size=15, color=muted)
    fig.text(
        0.055,
        0.800,
        "Both tires are mounted on the same front-left hub.\n"
        "The section below each view measures the gap at the crown.",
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

    for i, (name, radius, scene) in enumerate(trials):
        left = 0.075 + 0.485 * i
        fig.text(left, 0.736, name, size=19, weight="bold", color=ink)
        fig.text(left, 0.700, f"{radius:.0f} mm tire radius", size=12, color=muted)
        detail = fig.add_axes([left, 0.446, 0.40, 0.232])
        detail.imshow(imread(scene["closeup"]))
        detail.set_axis_off()
        ax = fig.add_axes([left, 0.165, 0.40, 0.248], facecolor="white")
        offset, body, tire = np.array(scene["profile"]).T
        ax.fill_between(offset, body, 600, color="#d2e1e1")
        ax.fill_between(offset, 245, tire, color="#526370")
        ax.fill_between(
            offset, body, tire, where=tire > body, interpolate=True, color="#e48c54"
        )
        ax.plot(offset, body, color="#205866", lw=1.9)
        ax.plot(offset, tire, color=ink, lw=1.7)
        ax.text(230, 564, "Arch underside", size=9, color="#205866")
        ax.text(230, 269, "Tire tread", size=9, color="white")
        if i:
            j = np.flatnonzero(offset == -100).item()
            ax.text(
                offset[j],
                (body[j] + tire[j]) / 2,
                "Overlap",
                ha="center",
                va="center",
                size=9,
                color="#502100",
            )
        center = np.flatnonzero(offset == 0).item()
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


with tempfile.TemporaryDirectory() as tmp:
    p = Path(tmp) / "garage"
    prepare("panel-van", p)
    cfg = p / "botty.json"
    cat = json.loads(cfg.read_text())
    stock = cat["parts"]["tire.slick@2"]
    trial_file = p / "oversize.glb"
    subprocess.run(
        ["node", ROOT / "tools/coachworks/arch_tire.mjs", trial_file], check=True
    )
    cat["parts"]["tire.tall@1"] = {
        **stock,
        "source": {"type": "whole", "file": "oversize.glb"},
    }
    cat["pins"]["oversize.glb"] = hashlib.sha256(trial_file.read_bytes()).hexdigest()
    cfg.write_text(json.dumps(cat))

    def cli(*args):
        return json.loads(subprocess.check_output([BIN, "--project", p, *args]))

    trials = []
    for i, (label, tire) in enumerate(
        [("Stock tire", "tire.slick@2"), ("Oversized trial", "tire.tall@1")]
    ):
        c = cli(
            "propose",
            "panel-van",
            "--set",
            "WheelFL__Tire=" + tire,
            "--set",
            "WheelFL__Rim=rim.turbine@2",
        )["candidate"]
        report = cli("inspect-fit", c, "front-fit.json")["report"]
        stage = cli("stage", c)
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
                p / stage["glb"],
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
        radius = next(
            f["value"]
            for f in report["findings"]
            if f["characteristic"].startswith("Front rolling")
        )
        trials.append((label, radius * 1000, scene))
    assert np.isclose(
        trials[0][2]["inner_radius"], trials[1][2]["inner_radius"], atol=1e-6
    )
    draw_plate(trials)
