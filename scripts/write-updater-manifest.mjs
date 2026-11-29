import { readFileSync, statSync, writeFileSync } from "node:fs";
import { basename } from "node:path";

const [repository, tag, installer, notesFile, output] = process.argv.slice(2);
if (!/^[\w.-]+\/[\w.-]+$/.test(repository ?? "") || !/^v\d+\.\d+\.\d+$/.test(tag ?? "") || !installer || !notesFile || !output) {
  throw new Error("Expected a repository, stable version tag, installer, release notes and output path.");
}

const version = tag.slice(1);
const asset = basename(installer);
if (asset !== `GameVault_${version}_x64-setup.exe` || !statSync(installer).size) {
  throw new Error("The signed Windows x64 installer for this tag is missing.");
}
const signature = readFileSync(`${installer}.sig`, "utf8").trim();
if (!/^[A-Za-z0-9+/]+={0,2}$/.test(signature) ||
    !Buffer.from(signature, "base64").toString("utf8").startsWith("untrusted comment:")) {
  throw new Error("The installer needs a Tauri updater signature.");
}
const notes = readFileSync(notesFile, "utf8").trim();
if (!notes) throw new Error("The release notes are empty.");

writeFileSync(output, JSON.stringify({
  version,
  notes,
  pub_date: new Date().toISOString(),
  platforms: {
    "windows-x86_64": {
      url: `https://github.com/${repository}/releases/download/${tag}/${asset}`,
      signature,
    },
  },
}, null, 2) + "\n");
