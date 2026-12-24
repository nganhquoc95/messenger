const fs = require('fs');
const path = require('path');

const root = __dirname;
const bundleDir = path.join(root, 'src-tauri', 'target', 'release', 'bundle');
const distDir = path.join(root, 'dist');
const artifactExtensions = new Set(['.exe', '.msi', '.sig']);

try {
  fs.rmSync(distDir, { recursive: true, force: true });
} catch (error) {
  // A file handle (for example, an open installer or Explorer window) can keep
  // the directory busy. Continue and overwrite the known artifacts instead of
  // failing the whole build.
  console.warn(`Could not clean ${distDir}: ${error.message}; copying over existing files.`);
}
fs.mkdirSync(distDir, { recursive: true });

let copied = 0;

for (const target of ['nsis', 'msi']) {
  const targetDir = path.join(bundleDir, target);
  if (!fs.existsSync(targetDir)) {
    console.warn(`Missing bundle target: ${targetDir}`);
    continue;
  }

  for (const file of fs.readdirSync(targetDir)) {
    if (!artifactExtensions.has(path.extname(file).toLowerCase())) {
      continue;
    }
    fs.copyFileSync(path.join(targetDir, file), path.join(distDir, file));
    copied += 1;
  }
}

if (copied === 0) {
  console.error('No installer artifacts found in', bundleDir);
  process.exit(1);
}

// Build the updater manifest from the signed installers. Tauri's updater looks up
// "<os>-<arch>-<bundle>" first and falls back to "<os>-<arch>", so both NSIS and MSI
// installs can check for updates from the same manifest.
const pkg = require('./package.json');
const version = pkg.version;
const repo = process.env.GITHUB_REPO || 'nganhquoc95/messenger';
const tag = process.env.GITHUB_TAG || `v${version}`;
const releaseBase = `https://github.com/${repo}/releases/download/${tag}`;
const installers = fs.readdirSync(distDir)
  .filter((file) => /\.(exe|msi)$/i.test(file))
  .sort();

if (installers.length === 0) {
  console.error('No installers found in', distDir);
  process.exit(1);
}

const platforms = {};
let fallback = null;

for (const file of installers) {
  const signatureFile = `${file}.sig`;
  if (!fs.existsSync(path.join(distDir, signatureFile))) {
    console.error(`Missing signature for ${file}`);
    process.exit(1);
  }

  const signature = fs.readFileSync(path.join(distDir, signatureFile), 'utf8').trim();
  if (!signature || Buffer.from(signature, 'base64').length === 0) {
    console.error(`Invalid signature for ${file}`);
    process.exit(1);
  }

  const target = /\.msi$/i.test(file)
    ? 'windows-x86_64-msi'
    : 'windows-x86_64-nsis';
  platforms[target] = {
    url: `${releaseBase}/${file}`,
    signature,
  };

  if (!fallback || /\.exe$/i.test(file)) {
    fallback = platforms[target];
  }
}

platforms['windows-x86_64'] = fallback;

const manifest = {
  version,
  notes: `Messenger ${version}`,
  pub_date: new Date().toISOString(),
  platforms,
};

fs.writeFileSync(path.join(distDir, 'latest.json'), `${JSON.stringify(manifest, null, 2)}\n`);
console.log(`Copied ${copied} artifact(s) to ${distDir}`);
console.log(`Wrote latest.json with ${Object.keys(platforms).length} platform entries for ${version}`);