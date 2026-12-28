#!/usr/bin/env node
// Creates the signed latest.json asset for a Sobia GitHub release.
// Usage: node scripts/sign-update-manifest.mjs <installer.exe> <version>
// The private JWK stays in ignored docs/local/ or SOBIA_RELEASE_SIGNING_KEY.
import { createHash, createPrivateKey, createPublicKey, sign, verify } from "node:crypto";
import { readFileSync, writeFileSync } from "node:fs";
import { basename, dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const [installerArg, version] = process.argv.slice(2);
if (!installerArg || !version) {
  console.error("Usage: node scripts/sign-update-manifest.mjs <installer.exe> <version>");
  process.exit(2);
}
if (!/^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/.test(version)) {
  throw new Error("version must be canonical MAJOR.MINOR.PATCH without a leading v");
}
const installer = resolve(installerArg);
const asset = basename(installer);
if (!/^[A-Za-z0-9][A-Za-z0-9._-]{0,118}\.exe$/.test(asset)) {
  throw new Error("installer must be a plain ASCII .exe filename");
}
const keyPath =
  process.env.SOBIA_RELEASE_SIGNING_KEY ||
  join(
    dirname(fileURLToPath(import.meta.url)),
    "..",
    "docs",
    "local",
    "release-signing-key.jwk.json",
  );
const jwk = JSON.parse(readFileSync(keyPath, "utf8"));
if (jwk.kty !== "OKP" || jwk.crv !== "Ed25519" || !jwk.d || !jwk.x) {
  throw new Error("release signing key must be a private Ed25519 JWK");
}
const bytes = readFileSync(installer);
const size = Buffer.byteLength(bytes);
if (size < 1 || size > 512 * 1024 * 1024) throw new Error("installer must be 1 byte..512 MiB");
const sha256 = createHash("sha256").update(bytes).digest("hex");
const payload = [
  "sobia-update-manifest-v1",
  `version=${version}`,
  `tag=v${version}`,
  "target=windows-x86_64",
  `asset=${asset}`,
  `sha256=${sha256}`,
  `size=${size}`,
  "",
].join("\n");
const pinnedSource = readFileSync(
  join(dirname(fileURLToPath(import.meta.url)), "..", "src-tauri", "src", "updater.rs"),
  "utf8",
);
const pinnedKey = pinnedSource.match(
  /pub const RELEASE_PUBLIC_KEY_HEX: &str =\s*"([0-9a-f]{64})";/,
)?.[1];
const derivedPublicKey = Buffer.from(jwk.x, "base64url").toString("hex");
if (!pinnedKey || derivedPublicKey !== pinnedKey) {
  throw new Error("signing key does not match the public key embedded in src-tauri/src/updater.rs");
}
const payloadBytes = Buffer.from(payload, "utf8");
const signatureBytes = sign(null, payloadBytes, createPrivateKey({ key: jwk, format: "jwk" }));
const verificationKey = createPublicKey({
  key: { kty: "OKP", crv: "Ed25519", x: jwk.x },
  format: "jwk",
});
if (!verify(null, payloadBytes, verificationKey, signatureBytes)) {
  throw new Error("generated Ed25519 signature did not verify with the pinned public key");
}
const signature = signatureBytes.toString("hex");
const manifest = {
  schema: 1,
  version,
  tag: `v${version}`,
  target: "windows-x86_64",
  asset,
  sha256,
  size,
  signature,
};
const output = join(dirname(installer), "latest.json");
writeFileSync(output, `${JSON.stringify(manifest, null, 2)}\n`, "utf8");
console.log(`Signed ${asset} (${size} bytes) as Sobia ${version}; wrote ${output}`);
