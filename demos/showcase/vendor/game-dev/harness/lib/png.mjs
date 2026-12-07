// Minimal PNG reader and writer on node:zlib: 8-bit RGB and RGBA, every filter type,
// no interlace. Captures are re-encoded with filter 0 so the Python graders read them
// with the shared pngio module and two encoders never disagree about identical pixels.

import { deflateSync, inflateSync, crc32 } from "node:zlib";
import { readFileSync, writeFileSync } from "node:fs";

const SIGNATURE = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);

function chunk(kind, data) {
  const head = Buffer.alloc(8);
  head.writeUInt32BE(data.length, 0);
  head.write(kind, 4, "latin1");
  const tail = Buffer.alloc(4);
  tail.writeUInt32BE(crc32(Buffer.concat([head.subarray(4), data])) >>> 0, 0);
  return Buffer.concat([head, data, tail]);
}

/** @returns {{ width: number, height: number, channels: 3 | 4, data: Buffer }} */
export function decodePng(buffer, name = "image") {
  if (buffer.length < 8 || !buffer.subarray(0, 8).equals(SIGNATURE)) throw new Error(`${name}: invalid PNG signature`);
  let offset = 8;
  let width = 0, height = 0, channels = 0;
  const parts = [];
  while (offset + 12 <= buffer.length) {
    const length = buffer.readUInt32BE(offset);
    const kind = buffer.toString("latin1", offset + 4, offset + 8);
    const content = buffer.subarray(offset + 8, offset + 8 + length);
    if (offset + 12 + length > buffer.length) throw new Error(`${name}: truncated PNG chunk`);
    if (kind === "IHDR") {
      width = content.readUInt32BE(0);
      height = content.readUInt32BE(4);
      channels = { 2: 3, 6: 4 }[content[9]] ?? 0;
      if (content[8] !== 8 || !channels || content[10] || content[11] || content[12]) {
        throw new Error(`${name}: unsupported PNG encoding (need 8-bit RGB or RGBA, no interlace)`);
      }
    } else if (kind === "IDAT") parts.push(content);
    else if (kind === "IEND") break;
    offset += length + 12;
  }
  if (!width || !height) throw new Error(`${name}: missing PNG header`);
  const raw = inflateSync(Buffer.concat(parts));
  const stride = width * channels;
  if (raw.length !== height * (stride + 1)) throw new Error(`${name}: invalid PNG raster`);
  const data = Buffer.alloc(height * stride);
  for (let y = 0; y < height; y += 1) {
    const filter = raw[y * (stride + 1)];
    const line = y * (stride + 1) + 1;
    const out = y * stride;
    for (let x = 0; x < stride; x += 1) {
      const left = x >= channels ? data[out + x - channels] : 0;
      const up = y > 0 ? data[out + x - stride] : 0;
      const corner = y > 0 && x >= channels ? data[out + x - stride - channels] : 0;
      let predicted = 0;
      if (filter === 1) predicted = left;
      else if (filter === 2) predicted = up;
      else if (filter === 3) predicted = (left + up) >> 1;
      else if (filter === 4) {
        const p = left + up - corner;
        const pa = Math.abs(p - left), pb = Math.abs(p - up), pc = Math.abs(p - corner);
        predicted = pa <= pb && pa <= pc ? left : pb <= pc ? up : corner;
      } else if (filter !== 0) throw new Error(`${name}: invalid PNG filter ${filter}`);
      data[out + x] = (raw[line + x] + predicted) & 0xff;
    }
  }
  return { width, height, channels, data };
}

export function encodePng({ width, height, channels, data }) {
  const stride = width * channels;
  if (data.length !== stride * height) throw new Error("encodePng: data length does not match the size");
  const raw = Buffer.alloc(height * (stride + 1));
  for (let y = 0; y < height; y += 1) {
    Buffer.from(data.buffer, data.byteOffset + y * stride, stride).copy(raw, y * (stride + 1) + 1);
  }
  const header = Buffer.alloc(13);
  header.writeUInt32BE(width, 0);
  header.writeUInt32BE(height, 4);
  header[8] = 8;
  header[9] = channels === 4 ? 6 : 2;
  return Buffer.concat([SIGNATURE, chunk("IHDR", header), chunk("IDAT", deflateSync(raw, { level: 9 })), chunk("IEND", Buffer.alloc(0))]);
}

/** Drop the alpha channel (screenshots are opaque). */
export function toRgb(image) {
  if (image.channels === 3) return image;
  const pixels = image.width * image.height;
  const data = Buffer.alloc(pixels * 3);
  for (let i = 0; i < pixels; i += 1) {
    data[i * 3] = image.data[i * 4];
    data[i * 3 + 1] = image.data[i * 4 + 1];
    data[i * 3 + 2] = image.data[i * 4 + 2];
  }
  return { width: image.width, height: image.height, channels: 3, data };
}

export const readPng = (path) => decodePng(readFileSync(path), path);
export const writePng = (path, image) => writeFileSync(path, encodePng(image));
/** Re-encode any supported PNG as filter-0 RGB. */
export const normalizePng = (buffer, name) => encodePng(toRgb(decodePng(buffer, name)));
