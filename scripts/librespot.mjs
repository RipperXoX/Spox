// Spox needs a few changes in librespot. This gets the published crates and puts `librespot.patch`
// into them, for `[patch.crates-io]` in Cargo.toml. It does nothing when that has been done.
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, mkdirSync, readFileSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const VERSION = "0.8.0";
/** The checksums crates.io gives, which are also in Cargo.lock of a build without the changes. */
const CRATES = {
  core: "168bbe1c416980ddd9a969ebd6b50fb6c924eb1a3ded194285fa8ec0e2b1c68b",
  connect: "4b2a21e9e19b906c6676b1a515fc5529d5414f69049f5a167dfb2ea3206e5a27",
};

const tauri = join(dirname(fileURLToPath(import.meta.url)), "..", "src-tauri");
const patch = join(tauri, "librespot.patch");
const target = join(tauri, ".librespot");
const work = `${target}.new`;
const sha256 = (data) => createHash("sha256").update(data).digest("hex");

const wanted = sha256(VERSION + readFileSync(patch, "utf8").replaceAll("\r\n", "\n"));
const stamp = join(target, "done");
if (existsSync(stamp) && readFileSync(stamp, "utf8") === wanted) process.exit(0);

console.log(`Preparing librespot ${VERSION}`);
rmSync(work, { recursive: true, force: true });
for (const [name, checksum] of Object.entries(CRATES)) {
  const file = `librespot-${name}-${VERSION}.crate`;
  const answer = await fetch(`https://static.crates.io/crates/librespot-${name}/${file}`);
  if (!answer.ok) throw new Error(`${file}: ${answer.status}`);
  const crate = Buffer.from(await answer.arrayBuffer());
  if (sha256(crate) !== checksum) throw new Error(`${file} is not the published one`);
  mkdirSync(join(work, name), { recursive: true });
  writeFileSync(join(work, file), crate);
  // Relative names, because some versions of tar take "C:" for another computer.
  execFileSync("tar", ["-xzf", file, "-C", name, "--strip-components=1"], { cwd: work, stdio: "inherit" });
  rmSync(join(work, file));
}
writeFileSync(join(work, "librespot.patch"), readFileSync(patch, "utf8").replaceAll("\r\n", "\n"));
// Inside a repository git would look for the files from its top.
execFileSync("git", ["apply", "--whitespace=nowarn", "librespot.patch"], {
  cwd: work,
  stdio: "inherit",
  env: { ...process.env, GIT_CEILING_DIRECTORIES: tauri },
});
if (!readFileSync(join(work, "connect/src/spirc.rs"), "utf8").includes("Spox:")) {
  throw new Error("librespot.patch was not applied");
}
writeFileSync(join(work, "done"), wanted);
rmSync(target, { recursive: true, force: true });
renameSync(work, target);
