import assert from "node:assert/strict";
import test from "node:test";
import {
  checkWindowsBinary,
  checkWindowsBuild,
} from "./check-windows-binary.mjs";

function binary(marker = "UNK") {
  const image = Buffer.alloc(512);
  image.write("MZ");
  image.writeUInt32LE(128, 60);
  image.writeUInt32LE(0x4550, 128);
  image.writeUInt16LE(0x8664, 132);
  image.writeUInt16LE(0x20b, 152);
  image.write("__TAURI_BUNDLE_TYPE_VAR_" + marker, 400);
  return image;
}

function signed(length, marker) {
  const image = Buffer.concat([binary(marker), Buffer.alloc(length, length)]);
  image.writeUInt32LE(length, 152 + 64);
  image.writeUInt32LE(512, 152 + 144);
  image.writeUInt32LE(length, 152 + 148);
  return image;
}

test("GPUI never permits the old NSIS bundle marker substitution", () => {
  checkWindowsBinary(binary(), binary());
  for (const other of [binary("NSS"), binary("MSI"), binary().subarray(1)])
    assert.throws(() => checkWindowsBinary(binary(), other), /differs/);
  assert.throws(
    () => checkWindowsBinary(signed(32), signed(48, "NSS"), true),
    /differs/,
  );
});

test("independently signed programs must both match the unsigned Cargo image", () => {
  const portable = signed(32),
    installed = signed(48);
  checkWindowsBuild(binary(), binary(), false);
  checkWindowsBuild(binary(), portable, true);
  checkWindowsBinary(portable, installed, true);
  assert.deepEqual(portable, signed(32));
  assert.deepEqual(installed, signed(48));
  assert.throws(() => checkWindowsBuild(binary(), portable, false));
  assert.throws(() => checkWindowsBuild(portable, portable, true));
  assert.throws(() => checkWindowsBinary(portable, installed));
  installed[390] ^= 1;
  assert.throws(() => checkWindowsBinary(portable, installed, true), /differs/);
  assert.throws(() => checkWindowsBuild(binary(), installed, true), /differs/);
});

test("reject malformed signatures, other architectures and unsigned substitutions", () => {
  for (const [pos, value] of [
    [0, 0],
    [128, 0],
    [132, 0x14c],
    [152, 0x10b],
    [296, 511],
    [300, 4],
    [300, 40],
  ]) {
    const bad = signed(32);
    bad.writeUInt32LE(value, pos);
    assert.throws(() => checkWindowsBinary(bad, bad, true));
  }
  assert.throws(() => checkWindowsBinary(binary(), binary(), true));
  assert.throws(() =>
    checkWindowsBinary(signed(32), signed(32).subarray(0, -1), true),
  );
});
