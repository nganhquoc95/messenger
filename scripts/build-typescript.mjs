import { readdir } from 'node:fs/promises';
import { extname, relative, resolve } from 'node:path';
import { build } from 'esbuild';

const sourceRoot = resolve('src');
const outputRoot = resolve('src-tauri/generated');

async function findTypeScriptFiles(directory) {
    const entries = await readdir(directory, { withFileTypes: true });
    const nestedFiles = await Promise.all(entries.map(async (entry) => {
        const path = resolve(directory, entry.name);
        if (entry.isDirectory()) {
            return findTypeScriptFiles(path);
        }
        return entry.isFile()
            && extname(entry.name) === '.ts'
            && !entry.name.endsWith('.d.ts')
            ? [path]
            : [];
    }));

    return nestedFiles.flat().sort();
}

const files = await findTypeScriptFiles(sourceRoot);
if (files.length === 0) {
    throw new Error(`No TypeScript entry points found under ${sourceRoot}`);
}

const entryPoints = Object.fromEntries(files.map((file) => [
    relative(sourceRoot, file).replace(/\.ts$/u, '').replaceAll('\\', '/'),
    file,
]));

await build({
    entryPoints,
    outdir: outputRoot,
    bundle: true,
    platform: 'browser',
    format: 'iife',
    target: 'es2020',
    minify: true,
});
