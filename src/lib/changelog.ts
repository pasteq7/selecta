import source from '../../CHANGELOG.md?raw';

// Release notes for the Updates panel: the CHANGELOG bundled with this build (plus its per-minor archives in
// docs/changelog), and the plain-text notes the update server sends for a newer version. Parsed into plain
// pieces so nothing is ever rendered as HTML.
const archives = import.meta.glob<string>('../../docs/changelog/*.md', {
  query: '?raw',
  import: 'default',
  eager: true,
});

export type Inline = { text: string; strong?: boolean; code?: boolean };
export type Block = { kind: 'item' | 'text'; parts: Inline[] } | { kind: 'heading'; text: string };
export type Release = { version: string; date: string | null; blocks: Block[]; changes: number };

const HEADER = /^## \[([^\]]+)\](?:\s*-\s*(\S+))?/;
const INLINE = /(\*\*[^*]+\*\*|`[^`]+`|\[[^\]]+\]\([^)\s]+\))/;

/** Bold, code and links (kept as their text) inside one line. */
export function inline(line: string): Inline[] {
  return line
    .split(INLINE)
    .filter(Boolean)
    .map((piece) => {
      if (piece.startsWith('**') && piece.endsWith('**') && piece.length > 4) {
        return { text: piece.slice(2, -2), strong: true };
      }
      if (piece.startsWith('`') && piece.endsWith('`') && piece.length > 2)
        return { text: piece.slice(1, -1), code: true };
      const link = /^\[([^\]]+)\]\([^)]+\)$/.exec(piece);
      return { text: link ? link[1] : piece };
    });
}

/** Bullets, `**Heading**` lines and paragraphs; link definitions and blank lines are dropped. */
export function blocks(lines: string[]): Block[] {
  const out: Block[] = [];
  for (const raw of lines) {
    const line = raw.trim();
    if (!line || /^\[[^\]]+\]:\s/.test(line)) continue;
    const item = /^[-*•]\s+(.*)$/.exec(line);
    const heading = /^\*\*([^*]+)\*\*:?$/.exec(line) ?? /^#{3,6}\s+(.*)$/.exec(line);
    if (item) out.push({ kind: 'item', parts: inline(item[1]) });
    else if (heading) out.push({ kind: 'heading', text: heading[1] });
    else out.push({ kind: 'text', parts: inline(line) });
  }
  return out;
}

/** Released versions, newest first. `[Unreleased]` is left out: this build doesn't ship it as a version. */
export function parseChangelog(text: string): Release[] {
  const releases: Release[] = [];
  let lines: string[] | null = null;
  let head: RegExpExecArray | null = null;
  const close = () => {
    if (!head || !lines || head[1].toLowerCase() === 'unreleased') return;
    const parsed = blocks(lines);
    releases.push({
      version: head[1],
      date: head[2] ?? null,
      blocks: parsed,
      changes: parsed.filter((b) => b.kind === 'item').length,
    });
  };
  for (const line of text.split(/\r?\n/)) {
    const match = HEADER.exec(line);
    if (match) {
      close();
      head = match;
      lines = [];
    } else if (lines && !line.startsWith('## ')) {
      lines.push(line);
    }
  }
  close();
  return releases;
}

/** Numeric dotted-version order; a pre-release suffix sorts before its release. */
export function compareVersions(a: string, b: string): number {
  const split = (v: string) => {
    const [core, pre = ''] = v.replace(/^v/, '').split('-', 2);
    return { parts: core.split('.').map((n) => Number.parseInt(n, 10) || 0), pre };
  };
  const x = split(a);
  const y = split(b);
  for (let i = 0; i < Math.max(x.parts.length, y.parts.length); i++) {
    const d = (x.parts[i] ?? 0) - (y.parts[i] ?? 0);
    if (d) return d;
  }
  if (x.pre === y.pre) return 0;
  if (!x.pre) return 1;
  if (!y.pre) return -1;
  return x.pre < y.pre ? -1 : 1;
}

export const bundledReleases: Release[] = [source, ...Object.values(archives)]
  .flatMap(parseChangelog)
  .sort((a, b) => compareVersions(b.version, a.version));
