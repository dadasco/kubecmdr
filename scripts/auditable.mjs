import { inflateSync } from "node:zlib";

export function decodePackages(data, invalid) {
  const decoded = inflateSync(data, {
    maxOutputLength: 8 * 1024 * 1024,
    info: true,
  });
  if (decoded.engine.bytesWritten !== data.length) invalid();
  const { packages } = JSON.parse(decoded.buffer.toString("utf8"));
  if (!Array.isArray(packages) || !packages.length) invalid();
  return packages;
}
