"""Read and write 8-bit RGB and RGBA PNG files with the standard library.

Shared by every kit that touches pixels. In this repo it lives at
capabilities/shared/pngio.py; tools/vendor.py copies it to
<game>/vendor/game-dev/shared/pngio.py, so the relative import path from a kit
(two or three levels up, then shared/) is the same in both places.
"""
import struct
import zlib

SIGNATURE = b"\x89PNG\r\n\x1a\n"


def chunk(kind, data):
    return (struct.pack(">I", len(data)) + kind + data +
            struct.pack(">I", zlib.crc32(kind + data)))


def write_png(path, width, height, channels, pixels):
    stride = width * channels
    assert len(pixels) == stride * height
    raw = b"".join(b"\0" + bytes(pixels[y * stride:(y + 1) * stride]) for y in range(height))
    path.write_bytes(SIGNATURE + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8,
                                                           {3: 2, 4: 6}[channels], 0, 0, 0))
                     + chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b""))


def read_png(path):
    data = path.read_bytes()
    if not data.startswith(SIGNATURE):
        raise ValueError(f"{path.name}: invalid PNG signature")
    offset = 8
    payload = []
    width = height = channels = 0
    while offset + 12 <= len(data):
        length = struct.unpack_from(">I", data, offset)[0]
        tag = data[offset + 4:offset + 8]
        content = data[offset + 8:offset + 8 + length]
        if offset + 12 + length > len(data) or zlib.crc32(tag + content) != struct.unpack_from(">I", data, offset + 8 + length)[0]:
            raise ValueError(f"{path.name}: invalid PNG chunk")
        if tag == b"IHDR":
            width, height, depth, mode, compression, filtering, interlace = struct.unpack(">IIBBBBB", content)
            channels = {2: 3, 6: 4}.get(mode, 0)
            if depth != 8 or not channels or any((compression, filtering, interlace)):
                raise ValueError(f"{path.name}: unsupported PNG encoding")
        elif tag == b"IDAT":
            payload.append(content)
        elif tag == b"IEND":
            break
        offset += length + 12

    raw = zlib.decompress(b"".join(payload))
    stride = width * channels + 1
    if not width or not height or len(raw) != height * stride:
        raise ValueError(f"{path.name}: invalid PNG raster")
    if not any(raw[y * stride] for y in range(height)):
        return width, height, channels, b"".join(raw[y * stride + 1:(y + 1) * stride] for y in range(height))
    return width, height, channels, unfilter(raw, width, height, channels, path.name)


def unfilter(raw, width, height, channels, name="png"):
    """Undo PNG row filters 1 to 4 (Sub, Up, Average, Paeth), as browsers and most encoders write them."""
    size = width * channels
    out = bytearray(size * height)
    previous = bytes(size)
    for y in range(height):
        kind = raw[y * (size + 1)]
        row = bytearray(raw[y * (size + 1) + 1:(y + 1) * (size + 1)])
        if kind == 1:
            for x in range(channels, size):
                row[x] = (row[x] + row[x - channels]) & 255
        elif kind == 2:
            for x in range(size):
                row[x] = (row[x] + previous[x]) & 255
        elif kind == 3:
            for x in range(size):
                left = row[x - channels] if x >= channels else 0
                row[x] = (row[x] + ((left + previous[x]) >> 1)) & 255
        elif kind == 4:
            for x in range(size):
                left = row[x - channels] if x >= channels else 0
                up = previous[x]
                corner = previous[x - channels] if x >= channels else 0
                estimate = left + up - corner
                a, b, c = abs(estimate - left), abs(estimate - up), abs(estimate - corner)
                row[x] = (row[x] + (left if a <= b and a <= c else up if b <= c else corner)) & 255
        elif kind:
            raise ValueError(f"{name}: invalid PNG filter {kind}")
        out[y * size:(y + 1) * size] = row
        previous = bytes(row)
    return bytes(out)
