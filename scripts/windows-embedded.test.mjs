import test from "node:test";
import assert from "node:assert/strict";
import { deflateSync } from "node:zlib";
import { windowsPackages } from "./check-windows-binary.mjs";

const entries = [{ name: "test", version: "1.0.0", source: "crates.io" }];
const section = 128 + 24 + 240;
function image() {
  const b = Buffer.alloc(1024);
  b.write("MZ");
  b.writeUInt32LE(128, 60);
  b.writeUInt32LE(0x4550, 128);
  b.writeUInt16LE(0x8664, 132);
  b.writeUInt16LE(1, 134);
  b.writeUInt16LE(240, 148);
  b.writeUInt16LE(0x20b, 152);
  b.write(".dep-v0", section);
  const bytes = deflateSync(JSON.stringify({ packages: entries }));
  b.writeUInt32LE(bytes.length, section + 8);
  b.writeUInt32LE(512, section + 16);
  b.writeUInt32LE(512, section + 20);
  bytes.copy(b, 512);
  return b;
}

test("read one bounded cargo-auditable section from Windows x64, excluding alignment padding", () => {
  assert.deepEqual(windowsPackages(image()), entries);
  for (const corrupt of [
    (b) => b.writeUInt16LE(0xaa64, 132),
    (b) => b.writeUInt16LE(0, 134),
    (b) => b.writeUInt16LE(65535, 148),
    (b) => b.writeUInt32LE(0, section + 20),
    (b) => b.writeUInt32LE(513, section + 16),
    (b) => b.writeUInt32LE(1, section + 16),
    (b) => b.writeUInt32LE(b.readUInt32LE(section + 8) + 1, section + 8),
    (b) => {
      b.writeUInt16LE(2, 134);
      b.copy(b, section + 40, section, section + 40);
    },
  ]) {
    const b = image();
    corrupt(b);
    assert.throws(() => windowsPackages(b));
  }
});
