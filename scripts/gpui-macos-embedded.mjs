import { inflateSync } from "node:zlib";

// cargo-auditable stores zlib-compressed JSON in a single Mach-O section.
// Syft intentionally omits packages tagged as build dependencies.
export function embeddedPackages(bytes) {
  const invalid = () => {
    throw Error("Invalid Apple Silicon cargo-auditable metadata");
  };
  if (
    bytes.readUInt32LE(0) !== 0xfeedfacf ||
    bytes.readUInt32LE(4) !== 0x100000c
  )
    invalid();
  let offset = 32,
    data;
  const end = offset + bytes.readUInt32LE(20);
  if (end > bytes.length) invalid();
  for (let i = 0; i < bytes.readUInt32LE(16); i++) {
    const size = bytes.readUInt32LE(offset + 4);
    if (size < 8 || offset + size > end) invalid();
    if (bytes.readUInt32LE(offset) === 0x19) {
      const sections = bytes.readUInt32LE(offset + 64);
      if (72 + sections * 80 !== size) invalid();
      for (let j = 0; j < sections; j++) {
        const pos = offset + 72 + j * 80;
        if (bytes.toString("latin1", pos, pos + 8) !== ".dep-v0\0") continue;
        const length = Number(bytes.readBigUInt64LE(pos + 40)),
          start = bytes.readUInt32LE(pos + 48);
        if (
          data ||
          bytes.toString("latin1", pos + 16, pos + 23) !== "__DATA\0" ||
          start < end ||
          !length ||
          start + length > bytes.length
        )
          invalid();
        data = bytes.subarray(start, start + length);
      }
    }
    offset += size;
  }
  if (offset !== end || !data) invalid();
  const decoded = inflateSync(data, {
    maxOutputLength: 8 * 1024 * 1024,
    info: true,
  });
  if (decoded.engine.bytesWritten !== data.length) invalid();
  const { packages } = JSON.parse(decoded.buffer.toString("utf8"));
  if (!Array.isArray(packages) || !packages.length) invalid();
  return packages;
}
