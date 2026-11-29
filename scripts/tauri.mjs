import { spawnSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

const args = process.argv.slice(2);
if (["build", "bundle", "dev"].includes(args[0]) && !args.includes("--help") && !args.includes("-h")) {
  let pubkey;
  try {
    pubkey = readFileSync(new URL("../src-tauri/updater.pub", import.meta.url), "utf8").trim();
    if (!pubkey) throw new Error("empty file");
  } catch {
    process.stderr.write("GameVault requires src-tauri/updater.pub. Copy the production Tauri public key there. See docs/UPDATER.md.\n");
    process.exit(1);
  }
  const separator = args.indexOf("--");
  const config = JSON.stringify({ plugins: { updater: { pubkey } } });
  args.splice(separator === -1 ? args.length : separator, 0, "--config", config);
}

const cli = fileURLToPath(new URL("../node_modules/@tauri-apps/cli/tauri.js", import.meta.url));
const result = spawnSync(process.execPath, [cli, ...args], { stdio: "inherit" });
if (result.error) throw result.error;
process.exit(result.status ?? 1);
