// Prints the "what's new" of one version in every language, as JSON ({ "es": [...], "en": [...] }),
// straight from the app's own translations (ui/src/lib/i18n/*.ts), so they are written once.
// Used by publish.ps1:  node tools/release/notes.mjs 1.0.0 [out.json]
// (to a file, in UTF-8: Windows PowerShell would read the console output in the old code page)
import { build } from 'esbuild';
import { readdirSync, writeFileSync } from 'node:fs';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';

const version = process.argv[2];
if (!version) throw new Error('usage: node notes.mjs <version>');
const id = 'v' + version.replace(/[^0-9A-Za-z]/g, '_');
const dir = join(dirname(fileURLToPath(import.meta.url)), '..', '..', 'ui', 'src', 'lib', 'i18n');
const out = {};
for (const file of readdirSync(dir).filter((f) => /^[a-z]{2}\.ts$/.test(f))) {
  const res = await build({ entryPoints: [join(dir, file)], bundle: true, write: false, format: 'esm', platform: 'node', logLevel: 'silent' });
  const mod = await import('data:text/javascript;base64,' + Buffer.from(res.outputFiles[0].text).toString('base64'));
  const text = mod.default?.whatsNew?.[id];
  if (typeof text !== 'string' || !text.trim()) {
    console.error(`Missing whatsNew.${id} in ${file}`);
    process.exit(1);
  }
  out[file.slice(0, 2)] = text.split('\n').map((s) => s.trim()).filter(Boolean);
}
if (process.argv[3]) writeFileSync(process.argv[3], JSON.stringify(out), 'utf8');
else process.stdout.write(JSON.stringify(out));
