// Keeps the project's Markdown docs from growing without bound.
// Run with `npm run docs:check` (also part of CI). Raise a limit only on purpose.
import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs';
import { dirname, join, relative } from 'node:path';

const root = new URL('..', import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, '$1');
const KB = 1024;

// Maximum size in bytes per file. Anything not listed gets DEFAULT_LIMIT.
const limits = {
  'CHANGELOG.md': 12 * KB,
  'README.md': 8 * KB,
  'CONTRIBUTING.md': 12 * KB,
  'SECURITY.md': 4 * KB,
  'docs/product/FEATURES.md': 4 * KB, // index only; behaviour lives in docs/product/features/
  'docs/product/features/library.md': 24 * KB,
  'docs/product/features/playback.md': 20 * KB,
  'docs/product/ARCHITECTURE.md': 32 * KB,
  'docs/product/GUIDE.md': 16 * KB,
};
const DEFAULT_LIMIT = 16 * KB;
const MAX_CHANGELOG_LINE = 140; // changelog entries are one-liners, not essays
// The changelog and its per-minor archives: the Updates panel shows them as one list, so they share one format.
const isChangelog = (rel) => rel === 'CHANGELOG.md' || rel.startsWith('docs/changelog/');
// Keep a Changelog groups, in the order a release lists them.
const CHANGE_GROUPS = ['Added', 'Changed', 'Deprecated', 'Removed', 'Fixed', 'Security'];
const problems = [];

/** Every bullet of a release sits under a known `### Group`, each group once and in order. */
function checkChangelog(rel, text) {
  let release = null;
  let last = -1;
  text.split(/\r?\n/).forEach((line, i) => {
    const at = `${rel}:${i + 1}`;
    if (/^## /.test(line)) {
      release = line;
      last = -1;
    } else if (/^### /.test(line)) {
      const group = CHANGE_GROUPS.indexOf(line.slice(4).trim());
      if (!release) problems.push(`${at}: group heading before any release.`);
      else if (group < 0) problems.push(`${at}: unknown group "${line.slice(4)}"; use ${CHANGE_GROUPS.join(', ')}.`);
      else if (group <= last) problems.push(`${at}: groups go in the order ${CHANGE_GROUPS.join(', ')}, once each.`);
      else last = group;
    } else if (/^#{4,} /.test(line)) {
      problems.push(`${at}: only ## releases and ### groups.`);
    } else if (release && /^\s*[-*] /.test(line) && last < 0) {
      problems.push(`${at}: change listed outside a ### group.`);
    }
  });
}

function* markdown(dir) {
  for (const name of readdirSync(dir)) {
    if (['node_modules', 'target', '.git', '.local', 'dist', 'third-party'].includes(name)) continue;
    const path = join(dir, name);
    if (statSync(path).isDirectory()) yield* markdown(path);
    else if (name.endsWith('.md')) yield path;
  }
}

const LINK = /\[[^\]]*\]\(([^)\s]+)\)/g;

for (const file of markdown(root)) {
  const rel = relative(root, file).replaceAll('\\', '/');
  if (rel.startsWith('.github/')) continue; // short templates
  const text = readFileSync(file, 'utf8');
  // Count line endings as LF: a CRLF checkout (Windows CI) must not weigh more than a local one.
  const size = Buffer.byteLength(text.replaceAll('\r\n', '\n'));
  const limit = limits[rel] ?? DEFAULT_LIMIT;
  if (size > limit) {
    problems.push(`${rel}: ${size} bytes, limit ${limit}. Trim it or split it; do not just raise the limit.`);
  }
  for (const m of text.matchAll(LINK)) {
    const target = m[1].split('#')[0];
    if (!target || /^[a-z]+:/i.test(target)) continue; // anchors and external links
    if (!existsSync(join(dirname(file), decodeURIComponent(target)))) problems.push(`${rel}: broken link ${m[1]}`);
  }
  if (isChangelog(rel)) {
    text.split(/\r?\n/).forEach((line, i) => {
      if (line.length > MAX_CHANGELOG_LINE) {
        problems.push(`${rel}:${i + 1}: line is ${line.length} chars, limit ${MAX_CHANGELOG_LINE}.`);
      }
    });
    checkChangelog(rel, text);
  }
}

if (problems.length) {
  console.error(problems.join('\n'));
  process.exit(1);
}
console.log('docs ok');
