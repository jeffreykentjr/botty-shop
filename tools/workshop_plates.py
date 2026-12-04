"""Lay out the garage contact sheet and caption the browser drive film."""

from pathlib import Path
import json
import subprocess

from PIL import Image, ImageChops, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parents[1]
src = ROOT / "target/workshop-captures"
out = ROOT / "book/src/figures"
catalog = json.loads((src / "fleet.json").read_text())
font = ImageFont.load_default(size=16)
width, height = 240, 165
sheet = Image.new("RGB", (5 * width, ((len(catalog) + 4) // 5) * height), "#ebe8df")
draw = ImageDraw.Draw(sheet)
for i, (name, entry) in enumerate(catalog.items()):
    x, y = (i % 5) * width, (i // 5) * height
    im = Image.open(src / (name + ".png")).convert("RGB")
    bg = im.getpixel((0, 0))
    silhouette = ImageChops.difference(im, Image.new("RGB", im.size, bg)).getbbox()
    if not silhouette:
        raise ValueError("Missing car in capture: " + name)
    im = im.crop(silhouette)
    factor = min((width - 24) / im.width, 124 / im.height)
    im = im.resize(
        (round(im.width * factor), round(im.height * factor)), Image.Resampling.LANCZOS
    )
    sheet.paste(im, (x + (width - im.width) // 2, y + (138 - im.height) // 2))
    draw.text(
        (x + 10, y + 141), name.replace("-", " ").title(), fill="#234037", font=font
    )
sheet.save(out / "fleet.webp", quality=87, method=6)
hero = Image.new("RGB", (3 * width, height), "#ebe8df")
for i, name in enumerate(["rally-v2", "panel-van", "paddock-sprint"]):
    index = list(catalog).index(name)
    x = (index % 5) * width
    y = (index // 5) * height
    hero.paste(sheet.crop((x, y, x + width, y + height)), (i * width, 0))
hero.save(out / "garage.webp", quality=91)
shots = json.loads((src / "shots.json").read_text())
# The first film frame for each edition shows its fitted nose. The isolated
# parts come from the shared comparison camera so their relative size survives.
paper = "#f8f7f2"
ink = "#1f383d"
plate = Image.new("RGB", (1040, 702), paper)
pen = ImageDraw.Draw(plate)
pen.text(
    (38, 18), "Rally front assembly", font=ImageFont.load_default(size=38), fill=ink
)
pen.text(
    (40, 72),
    "Stock and sport noses, installed and isolated",
    font=ImageFont.load_default(size=21),
    fill=ink,
)
pair = Image.open(src / "front-pair.png").convert("RGB")
for column, (edition, kind) in enumerate(
    [("rally-v1", "Stock nose"), ("rally-v2", "Sport nose")]
):
    x = 32 + column * 500
    pen.text(
        (x + 12, 123),
        edition.replace("-", " ").capitalize(),
        font=ImageFont.load_default(size=26),
        fill=ink,
    )
    mounted = Image.open(src / f"{edition}-mounted.png").convert("RGB")
    half = pair.width // 2
    isolated = pair.crop((column * half, 0, (column + 1) * half, pair.height))
    for image, y, size, common_scale in [
        (mounted, 165, (480, 245), None),
        (isolated, 484, (480, 194), 0.9),
    ]:
        # Crop only the background, then center both components at a common scale.
        bounds = ImageChops.difference(
            image, Image.new("RGB", image.size, image.getpixel((0, 0)))
        ).getbbox()
        if not bounds:
            raise ValueError(f"Empty capture for {edition}")
        subject = image.crop(bounds)
        scale = common_scale or min(
            (size[0] - 32) / subject.width, (size[1] - 24) / subject.height
        )
        subject = subject.resize(
            (round(subject.width * scale), round(subject.height * scale)),
            Image.Resampling.LANCZOS,
        )
        if subject.width > size[0] or subject.height > size[1]:
            raise ValueError(f"Clipped {edition} front")
        tile = Image.new("RGB", size, image.getpixel((0, 0)))
        tile.paste(
            subject, ((size[0] - subject.width) // 2, (size[1] - subject.height) // 2)
        )
        plate.paste(tile, (x, y))
    pen.text((x + 12, 424), kind, font=ImageFont.load_default(size=24), fill=ink)
    pen.text(
        (x + 12, 454),
        catalog[edition]["parts"]["Front"],
        font=ImageFont.load_default(size=18),
        fill="#465f64",
    )
plate.save(out / "matched-noses.png")
for i, shot in enumerate(shots):
    frame = Image.new("RGB", (720, 440), "#193b36")
    frame.paste(Image.open(shot["file"]), (0, 0))
    ImageDraw.Draw(frame).text(
        (20, 407), shot["caption"], font=ImageFont.load_default(size=19), fill="#ffedd3"
    )
    frame.save(src / f"film-{i:03}.png")
subprocess.run(
    [
        "ffmpeg",
        "-loglevel",
        "error",
        "-y",
        "-framerate",
        "6",
        "-i",
        str(src / "film-%03d.png"),
        "-c:v",
        "libvpx-vp9",
        "-b:v",
        "0",
        "-crf",
        "32",
        "-pix_fmt",
        "yuv420p",
        str(out / "rally-swap.webm"),
    ],
    check=True,
)
