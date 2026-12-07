"""Serve the local proving ground. Give --project and --edition to drive your own release,
or --showcase to serve the build-and-drive showcase in demos/showcase/site."""

import argparse
import functools
import hashlib
import json
import os
from http.server import BaseHTTPRequestHandler, SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
import subprocess
from urllib.parse import unquote, urlparse

ROOT = Path(__file__).resolve().parents[1]


def deliveries(project=None, edition=None):
    if project:
        binary = os.environ.get("BOTTY_SHOP_BIN", "botty-shop")
        base = [binary, "--project", str(project), "--json"]
        subprocess.run(base + ["stage", edition], check=True, stdout=subprocess.DEVNULL)
        receipt = json.loads(subprocess.check_output(base + ["show", edition]))["release"]
        rows = {edition: (project / receipt["glb"], receipt, "Project")}
    else:
        editions = json.loads((ROOT / "evidence/releases.json").read_text())["editions"]
        rows = {
            name: (ROOT / "evidence/cars" / f"{name}.glb", r, "Workshop")
            for name, r in editions.items()
        }
        kenney = json.loads((ROOT / "evidence/kenney.json").read_text())
        rows["club-racer"] = (
            ROOT / "evidence/cars/club-racer.glb",
            kenney["release"],
            "Competition",
        )
        from fleet import family

        for source in sorted((ROOT / "kits/fleet/editions").glob("*.json")):
            r = json.loads(source.read_text())
            rows[source.stem] = (source.with_suffix(".glb"), r, family(source.stem))
        from coachworks import KIT, LIBRARY

        for source in sorted((KIT / "editions").glob("*.json")):
            receipt = json.loads(source.read_text())
            rows[source.stem] = (
                source.with_suffix(".glb"),
                receipt,
                LIBRARY["designs"][source.stem]["family"],
            )
    for name, (path, receipt, _) in rows.items():
        if hashlib.sha256(path.read_bytes()).hexdigest() != receipt["sha256"]:
            raise ValueError(f"{name} differs from its released digest")
    return rows


def inventory(project=None, edition=None):
    return {name: row[0] for name, row in deliveries(project, edition).items()}


class Track(BaseHTTPRequestHandler):
    def __init__(self, *args, cars, **kwargs):
        self.cars = cars
        super().__init__(*args, **kwargs)

    def do_GET(self):
        url = unquote(urlparse(self.path).path)
        if url == "/editions":
            data = json.dumps(list(self.cars)).encode()
            mime = "application/json"
        elif url == "/catalog":
            data = json.dumps(self.server.catalog).encode()
            mime = "application/json"
        elif url.startswith("/car/") and url[5:] in self.cars:
            data = self.cars[url[5:]].read_bytes()
            mime = "model/gltf-binary"
        elif url == "/library":
            data = self.server.library_bytes
            mime = "application/json"
        elif url.startswith("/part/") and url[6:] in self.server.part_files:
            data = self.server.part_files[url[6:]].read_bytes()
            mime = "model/gltf-binary"
        elif url.startswith("/plate/") and url[7:] in self.server.plates:
            data = self.server.plates[url[7:]].read_bytes()
            mime = "image/webp"
        elif url in (
            "/",
            "/track.js",
            "/garage",
            "/garage.js",
            "/shelf",
            "/shelf.js",
            "/workshop.css",
        ):
            path = (
                ROOT
                / "demos/web"
                / {
                    "/": "index.html",
                    "/track.js": "track.bundle.js",
                    "/garage": "garage.html",
                    "/garage.js": "garage.bundle.js",
                    "/shelf": "shelf.html",
                    "/shelf.js": "shelf.js",
                    "/workshop.css": "workshop.css",
                }[url]
            )
            data = path.read_bytes()
            mime = (
                "text/css"
                if url.endswith(".css")
                else (
                    "text/html"
                    if url in ("/", "/garage", "/shelf")
                    else "text/javascript"
                )
            )
        else:
            self.send_error(404)
            return
        self.send_response(200)
        self.send_header("Content-Type", mime)
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--project", type=Path)
    parser.add_argument("--edition")
    parser.add_argument("--port", type=int, default=8040)
    parser.add_argument("--showcase", action="store_true",
                        help="serve demos/showcase/site, the static build-and-drive page")
    args = parser.parse_args()
    if args.showcase:
        if args.project or args.edition:
            parser.error("--showcase serves the committed site; leave out --project and --edition")
        site = ROOT / "demos" / "showcase" / "site"
        handler = functools.partial(SimpleHTTPRequestHandler, directory=str(site))
        try:
            server = ThreadingHTTPServer(("127.0.0.1", args.port), handler)
        except OSError as error:
            parser.error(f"Port {args.port} is unavailable ({error.strerror}); pass --port N")
        print(f"Open http://127.0.0.1:{server.server_port}/", flush=True)
        server.serve_forever()
    if bool(args.project) != bool(args.edition):
        parser.error("Supply --project and --edition together")
    rows = deliveries(args.project, args.edition)
    handler = functools.partial(
        Track, cars={name: row[0] for name, row in rows.items()}
    )
    try:
        server = ThreadingHTTPServer(("127.0.0.1", args.port), handler)
    except OSError as error:
        parser.error(f"Port {args.port} is unavailable ({error.strerror}); pass --port N")
    server.catalog = {
        name: {
            "edition": name,
            "family": family,
            "candidate": receipt["candidate"],
            "digest": receipt["sha256"],
            "parts": {
                role: slot["id"] for role, slot in receipt["bom"]["slots"].items()
            },
        }
        for name, (_, receipt, family) in rows.items()
    }
    from coachworks import KIT, LIBRARY

    server.library_bytes = json.dumps(LIBRARY).encode()
    server.part_files = {}
    for revision, part in LIBRARY["parts"].items():
        path = KIT / part["file"]
        if hashlib.sha256(path.read_bytes()).hexdigest() != part["sha256"]:
            raise ValueError(f"Changed shelf part {revision}")
        server.part_files[revision] = path
    server.plates = {
        p.stem.removeprefix("shelf-"): p
        for p in (ROOT / "book/src/figures").glob("shelf-*.webp")
    }
    if not args.project:
        groups = json.loads((ROOT / "kits/body-families.json").read_text())
        classified = set()
        for family, designs in groups.items():
            for design, names in designs.items():
                for name in names:
                    if name in classified:
                        raise ValueError("Edition has multiple body designs: " + name)
                    server.catalog[name].update(family=family, body_design=design)
                    classified.add(name)
        if classified != server.catalog.keys():
            raise ValueError("Unclassified fleet edition")
    print(f"Open http://127.0.0.1:{server.server_port}/", flush=True)
    server.serve_forever()
