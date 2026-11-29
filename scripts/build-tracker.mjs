import { spawnSync } from 'node:child_process';
import { copyFileSync, mkdirSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import path from 'node:path';
const root=path.resolve(path.dirname(fileURLToPath(import.meta.url)),'..');
const release=process.argv.includes('--release');
// Bootstrap the sidecar before Tauri validates the bundle's external binary path.
const overlay=JSON.parse(process.env.TAURI_CONFIG??'{}');
overlay.bundle={...overlay.bundle,externalBin:[]};
const run=(program,args)=>{const result=spawnSync(program,args,{cwd:root,stdio:'inherit',env:{...process.env,TAURI_CONFIG:JSON.stringify(overlay)}});if(result.error)throw result.error;if(result.status!==0)process.exit(result.status??1);};
run('cargo',['build','--manifest-path','src-tauri/Cargo.toml','--bin','gamevault-tracker',...(release?['--release']:[])]);
const target=spawnSync('rustc',['-vV'],{encoding:'utf8'}).stdout.match(/^host: (.+)$/m)?.[1];
if(!target)throw new Error('Cannot determine the Rust target triple');
mkdirSync(path.join(root,'src-tauri/binaries'),{recursive:true});
copyFileSync(path.join(root,`src-tauri/target/${release?'release':'debug'}/gamevault-tracker.exe`),path.join(root,`src-tauri/binaries/gamevault-tracker-${target}.exe`));
