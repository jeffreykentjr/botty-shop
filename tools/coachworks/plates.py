"""Draw orthographic stock plates from the released meshes and shelf geometry."""

import json
import math
from pathlib import Path
import struct

import numpy as np
from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parents[2]
KIT = ROOT / "kits/coachworks"
OUT = ROOT / "book/src/figures"
LIBRARY = json.loads((KIT / "library.json").read_text())
W, H = 220, 154


def geometry(path):
    raw = path.read_bytes()
    n = struct.unpack_from("<I", raw, 12)[0]
    doc = json.loads(raw[20 : 20 + n])
    data = memoryview(raw)[28 + n :]

    def attr(i):
        a = doc["accessors"][i]
        v = doc["bufferViews"][a["bufferView"]]
        dtype = {5126: "<f4", 5123: "<u2", 5125: "<u4", 5121: "u1"}[a["componentType"]]
        dim = {"SCALAR": 1, "VEC3": 3}[a["type"]]
        offset = v.get("byteOffset", 0) + a.get("byteOffset", 0)
        return np.ndarray(
            (a["count"], dim),
            dtype,
            buffer=data,
            offset=offset,
            strides=(
                v.get("byteStride", np.dtype(dtype).itemsize * dim),
                np.dtype(dtype).itemsize,
            ),
        )

    tris, colors = [], []
    for node in doc["nodes"]:
        if "mesh" not in node:
            continue
        # Coachworks exports keep vertices in car axes. Each fitted position has a translation.
        assert not any(p in node for p in ("matrix", "rotation", "scale")), path
        for prim in doc["meshes"][node["mesh"]]["primitives"]:
            pos = attr(prim["attributes"]["POSITION"]) + node.get(
                "translation", [0, 0, 0]
            )
            idx = attr(prim["indices"]).reshape(-1, 3)
            tri = pos[idx]
            tris.append(tri)
            mat = doc["materials"][prim["material"]]["pbrMetallicRoughness"]
            colors.append(
                np.tile(mat.get("baseColorFactor", [1] * 4)[:3], (len(tri), 1))
            )
    return np.concatenate(tris), np.concatenate(colors)


def render(path, label, size=(W, H), wheel=False):
    tri, rgb = geometry(path)
    view = np.array([1, 0.54, -0.81]) if wheel else np.array([0.9, 0.59, -1.12])
    view /= np.linalg.norm(view)
    right = np.cross([0, 1, 0], view)
    right /= np.linalg.norm(right)
    up = np.cross(view, right)
    xy = tri @ np.array([right, -up]).T
    xy -= xy.min(axis=(0, 1))
    span = xy.max(axis=(0, 1))
    width, height = size
    scale = min((width - 28) / max(span[0], 0.01), (height - 39) / max(span[1], 0.01))
    xy = xy * scale + [
        (width - span[0] * scale) / 2,
        (height - 26 - span[1] * scale) / 2,
    ]
    normals = np.cross(tri[:, 1] - tri[:, 0], tri[:, 2] - tri[:, 0])
    normals /= np.maximum(1e-15, np.linalg.norm(normals, axis=1))[:, None]
    shade = 0.58 + 0.45 * np.maximum(0, normals @ np.array([0.38, 0.84, -0.38]))
    cols = (255 * np.clip((rgb * shade[:, None]) ** (1 / 2.2), 0, 1)).astype("uint8")
    canvas = np.full((height * 2, width * 2, 3), [235, 232, 223], dtype=np.uint8)
    depth = np.full(canvas.shape[:2], -np.inf)
    z = tri @ view
    for i in np.flatnonzero(normals @ view > 0):
        a, b, c = xy[i] * 2
        lo = np.floor(np.minimum(np.minimum(a, b), c)).astype(int).clip(min=0)
        hi = (
            np.ceil(np.maximum(np.maximum(a, b), c))
            .astype(int)
            .clip(max=[width * 2 - 1, height * 2 - 1])
        )
        if (lo > hi).any():
            continue
        y, x = np.ogrid[lo[1] : hi[1] + 1, lo[0] : hi[0] + 1]
        dx = x + 0.5 - a[0]
        dy = y + 0.5 - a[1]
        ab = b - a
        ac = c - a
        det = ab[0] * ac[1] - ac[0] * ab[1]
        if abs(det) < 1e-8:
            continue
        u = (dx * ac[1] - dy * ac[0]) / det
        v = (dy * ab[0] - dx * ab[1]) / det
        val = z[i, 0] + u * (z[i, 1] - z[i, 0]) + v * (z[i, 2] - z[i, 0])
        area = np.s_[lo[1] : hi[1] + 1, lo[0] : hi[0] + 1]
        visible = (u >= 0) & (v >= 0) & (u + v <= 1) & (val > depth[area])
        depth[area][visible] = val[visible]
        canvas[area][visible] = cols[i]
    image = Image.fromarray(canvas)
    image = image.resize((width, height), Image.Resampling.LANCZOS)
    draw = ImageDraw.Draw(image)
    draw.text(
        (11, height - 22),
        label.replace("-", " ").title(),
        font=ImageFont.load_default(size=14),
        fill="#233f3b",
    )
    return image


def sheet(name, items, columns=4):
    page = Image.new(
        "RGB", (W * columns, H * math.ceil(len(items) / columns)), "#ebe8df"
    )
    for i, (path, label) in enumerate(items):
        page.paste(
            render(path, label, wheel=name in ("rim", "tire")),
            ((i % columns) * W, (i // columns) * H),
        )
    page.save(OUT / ("shelf-" + name + ".webp"), quality=89, method=6)


if __name__ == "__main__":
    for kind in ("rim", "tire", "axle", "front", "lamp", "wing", "cargo"):
        sheet(
            kind,
            [
                (KIT / p["file"], p["name"])
                for p in LIBRARY["parts"].values()
                if p["kind"] == kind
            ],
        )
    sheet(
        "bodies",
        [(KIT / "editions" / (name + ".glb"), name) for name in LIBRARY["designs"]],
        3,
    )
