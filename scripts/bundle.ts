// Builds the installer for this machine and drops a clean, shareable copy in the project root.
//
//   bun run bundle        # Windows → anotes_<version>_x64_en-US.msi
//                         # macOS   → anotes_<version>_<arch>.dmg
//
// Tauri only builds for the system it runs on, so the MSI has to be built on Windows (see WINDOWS.md)
// and the DMG on a Mac.
//
// "Clean" means the copy in the root carries nothing from this machine that would stop someone else
// opening it after it arrives by email: no read-only flag, no "downloaded from the internet" marker, no
// permissions locked to the builder's account, and no stale installer from an earlier build sitting next
// to it under a similar name.

import { $ } from "bun";
import { chmodSync, copyFileSync, existsSync, readdirSync, rmSync, statSync } from "node:fs";
import { basename, join } from "node:path";

const root = join(import.meta.dir, "..");
const tauriDir = join(root, "src-tauri");
const isWindows = process.platform === "win32";
const isMac = process.platform === "darwin";

if (!isWindows && !isMac) {
  console.error("bun run bundle makes an .msi on Windows or a .dmg on macOS; this is neither.");
  process.exit(1);
}

const kind = isWindows ? "msi" : "dmg";

// The bundled database must be readable by whoever installs the app, not only by the account that
// built it — a 600 file inside the .app is unreadable to every other user on a shared Mac.
const db = join(tauriDir, "resources", "bibles.sqlite");
if (!existsSync(db)) {
  console.error(`Missing ${db} — the installer would ship with no Bible text.`);
  process.exit(1);
}
if (!isWindows) chmodSync(db, 0o644);

console.log(`Building the ${kind}…`);
let build = await $`bun run tauri build --bundles ${kind}`.cwd(root).nothrow();

// The DMG step asks Finder (over AppleScript) to lay out the window, and macOS times that out when the
// terminal has no Automation permission for Finder. With CI set, Tauri skips the layout step: the DMG
// still holds the app and the Applications shortcut, just without the arranged window. The compiled app
// is cached, so the retry only re-bundles.
if (build.exitCode !== 0 && isMac && !process.env.CI) {
  console.log("\nThe DMG window layout step failed (Finder automation); retrying without it…");
  build = await $`bun run tauri build --bundles ${kind}`.cwd(root).env({ ...process.env, CI: "true" }).nothrow();
}
if (build.exitCode !== 0) {
  console.error(`\nThe ${kind} build failed (exit ${build.exitCode}); see the output above.`);
  process.exit(build.exitCode || 1);
}

// Newest installer of this kind anywhere under target/ (release/, or <triple>/release/ when built with
// --target).
function findInstallers(dir: string): string[] {
  if (!existsSync(dir)) return [];
  const found: string[] = [];
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const path = join(dir, entry.name);
    if (entry.isDirectory()) found.push(...findInstallers(path));
    else if (entry.name.endsWith(`.${kind}`) && dir.endsWith(join("bundle", kind))) found.push(path);
  }
  return found;
}
const built = findInstallers(join(tauriDir, "target")).sort(
  (a, b) => statSync(b).mtimeMs - statSync(a).mtimeMs,
)[0];
if (!built) {
  console.error(`The build finished but no .${kind} was found under src-tauri/target.`);
  process.exit(1);
}

// Old installers in the root would be easy to attach by mistake; only the one just built stays.
for (const name of readdirSync(root)) {
  if (name.startsWith("anotes_") && name.endsWith(`.${kind}`)) rmSync(join(root, name), { force: true });
}

const dest = join(root, basename(built));
if (isMac) {
  // Tauri writes a zlib DMG (~28 MB here). LZMA (ULMO, macOS 10.15+) gets it to ~21 MB, under the
  // 25 MB attachment limit of Gmail and Outlook. hdiutil writes a brand-new file, so nothing from the
  // build output's metadata comes along.
  const converted = await $`hdiutil convert ${built} -format ULMO -o ${dest} -quiet`.nothrow();
  if (converted.exitCode !== 0) copyFileSync(built, dest);
} else {
  copyFileSync(built, dest);
}

if (isWindows) {
  // A fresh copy already inherits the folder's permissions; these make sure of it, and clear what a
  // copy can still carry: the read-only bit and the Zone.Identifier (internet download) stream.
  await $`attrib -R ${dest}`.quiet().nothrow();
  await $`powershell -NoProfile -Command ${`Unblock-File -LiteralPath '${dest}'`}`.quiet().nothrow();
  await $`icacls ${dest} /inheritance:e`.quiet().nothrow();
  const users = "*S-1-5-32-545:(RX)"; // BUILTIN\Users by SID, so it works in any Windows language
  await $`icacls ${dest} /grant ${users}`.quiet().nothrow();
} else {
  chmodSync(dest, 0o644);
  // Quarantine and provenance attributes from this machine have no business travelling with it.
  await $`xattr -c ${dest}`.quiet().nothrow();
}

const bytes = statSync(dest).size;
const mb = bytes / 1024 / 1024;
const hash = new Bun.CryptoHasher("sha256").update(await Bun.file(dest).arrayBuffer()).digest("hex");

console.log(`\nReady to share: ${basename(dest)}`);
console.log(`  size    ${mb.toFixed(1)} MB`);
console.log(`  sha256  ${hash}`);
if (mb > 25) {
  console.log(
    "\n  Larger than the 25 MB most email providers accept as an attachment (Gmail, Outlook)." +
      "\n  Gmail will offer to send it as a Google Drive link instead, which works fine.",
  );
}
