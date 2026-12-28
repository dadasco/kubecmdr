import { readFileSync } from "node:fs";

import { decodePackages } from "./auditable.mjs";

// The PE raw size includes alignment padding. Only the virtual size belongs
// to the zlib stream. Never search arbitrary payload bytes for a second copy.
export function windowsPackages(image) {
  const invalid = () => {
    throw Error("Invalid Windows cargo-auditable metadata");
  };
  const pe = peHeader(image);
  const count = image.readUInt16LE(pe + 6);
  const optionalSize = image.readUInt16LE(pe + 20);
  const table = pe + 24 + optionalSize,
    end = table + 40 * count;
  if (optionalSize < 152 || end > image.length) invalid();
  let data;
  for (let pos = table; pos < end; pos += 40) {
    if (image.toString("latin1", pos, pos + 8) !== ".dep-v0\0") continue;
    const length = image.readUInt32LE(pos + 8),
      size = image.readUInt32LE(pos + 16),
      start = image.readUInt32LE(pos + 20);
    if (
      data ||
      !length ||
      length > size ||
      start < end ||
      start + size > image.length
    )
      invalid();
    data = image.subarray(start, start + length);
  }
  if (!data) invalid();
  return decodePackages(data, invalid);
}

function peHeader(image) {
  const pe = image.readUInt32LE(60);
  const optional = pe + 24;
  if (
    image.readUInt16LE(0) !== 0x5a4d ||
    pe < 64 ||
    image.readUInt32LE(pe) !== 0x4550 ||
    image.readUInt16LE(pe + 4) !== 0x8664 ||
    image.readUInt16LE(optional) !== 0x20b
  )
    throw Error("Expected AMD64 PE32+");
  return pe;
}

// Authenticate each signature in PowerShell first. SignTool changes the PE
// checksum and security directory and appends the certificate table at EOF.
function payload(image, signed) {
  const optional = peHeader(image) + 24;
  const directory = optional + 112 + 4 * 8;
  const start = image.readUInt32LE(directory);
  const size = image.readUInt32LE(directory + 4);
  if (
    signed
      ? start < directory + 8 ||
        start % 8 ||
        size < 8 ||
        size % 8 ||
        start + size !== image.length
      : start !== 0 || size !== 0
  )
    throw Error("Invalid Authenticode certificate table");
  const bytes = Buffer.from(image.subarray(0, signed ? start : image.length));
  bytes.fill(0, optional + 64, optional + 68);
  bytes.fill(0, directory, directory + 8);
  return bytes;
}

// GPUI has no Tauri bundle marker. Compare every byte, including resources.
export function checkWindowsBinary(portable, installed, signed = false) {
  if (signed) {
    portable = payload(portable, true);
    installed = payload(installed, true);
  }
  if (!portable.equals(installed))
    throw Error("Installed executable differs from portable app");
}

export function checkWindowsBuild(compiled, portable, signed) {
  const original = payload(compiled, false);
  if (
    signed
      ? !original.equals(payload(portable, true))
      : !compiled.equals(portable)
  )
    throw Error("Portable app differs from GPUI compiler output");
}

if (import.meta.main) {
  checkWindowsBinary(
    readFileSync(process.argv[2]),
    readFileSync(process.argv[3]),
    process.argv[4] === "--signed",
  );
}
