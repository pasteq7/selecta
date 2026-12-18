// Marks the typed words where they show in the library's results, the way search matched them: case, accents and
// quote style ignored (`library/search.rs`). Painted with the CSS Custom Highlight API, so no row's markup changes.

const NAME = 'search';
// Text that is not a result (the empty state) and columns that hold no searched text: format, year, plays, stars.
const SKIP = '.empty,.meta,.audio,.year,.plays,.row-stars,.rating-text,[aria-hidden="true"],button[aria-label^="Rate"]';

const SPELLED: Record<string, string> = {
  ß: 'ss',
  æ: 'ae',
  œ: 'oe',
  þ: 'th',
  ø: 'o',
  đ: 'd',
  ð: 'd',
  ł: 'l',
  ħ: 'h',
  ı: 'i',
  ς: 'σ',
  '‘': "'",
  '’': "'",
  '“': '"',
  '”': '"',
};

/** One character as search compares it (search.rs `normalize`, a character at a time). */
function normalizeChar(c: string): string {
  let out = '';
  let base = ' ';
  for (const d of c.normalize('NFKC').toLowerCase().normalize('NFD')) {
    if (/\p{M}/u.test(d)) {
      const accent = base === 'е' ? d === '̈' : base < 'Ѐ' && d >= '̀' && d <= 'ͯ';
      if (!accent) out += d;
      continue;
    }
    base = d;
    out += SPELLED[d] ?? d;
  }
  return out.normalize('NFC');
}

function normalize(s: string): string {
  let out = '';
  for (const c of s) out += normalizeChar(c);
  return out;
}

/** The words search looks for; one inside another adds nothing. */
export function searchWords(search: string): string[] {
  const words = normalize(search).split(/\s+/).filter(Boolean);
  words.sort((a, b) => b.length - a.length);
  const kept: string[] = [];
  for (const w of words) if (!kept.some((k) => k.includes(w))) kept.push(w);
  return kept;
}

/** Where each word is found in `text`, as [start, end) offsets into the text as shown. */
export function matchRanges(text: string, words: string[]): [number, number][] {
  if (!words.length || !text) return [];
  // Map every unit of the normalized text back to the character it came from.
  let folded = '';
  const from: number[] = [];
  const to: number[] = [];
  let at = 0;
  for (const c of text) {
    const n = normalizeChar(c);
    for (let i = 0; i < n.length; i++) {
      from.push(at);
      to.push(at + c.length);
    }
    folded += n;
    at += c.length;
  }
  const ranges: [number, number][] = [];
  for (const word of words) {
    for (let i = folded.indexOf(word); i >= 0; i = folded.indexOf(word, i + word.length))
      ranges.push([from[i], to[i + word.length - 1]]);
  }
  return ranges;
}

const supported = () => typeof CSS !== 'undefined' && 'highlights' in CSS && typeof Highlight !== 'undefined';

function paint(node: HTMLElement, words: string[]) {
  if (!supported()) return;
  if (!words.length) return void CSS.highlights.delete(NAME);
  const marks: Range[] = [];
  const walker = document.createTreeWalker(node, NodeFilter.SHOW_TEXT, {
    acceptNode: (t) =>
      !t.nodeValue?.trim() || t.parentElement?.closest(SKIP) ? NodeFilter.FILTER_REJECT : NodeFilter.FILTER_ACCEPT,
  });
  for (let t = walker.nextNode(); t; t = walker.nextNode()) {
    for (const [start, end] of matchRanges(t.nodeValue ?? '', words)) {
      const range = new Range();
      range.setStart(t, start);
      range.setEnd(t, end);
      marks.push(range);
    }
  }
  CSS.highlights.set(NAME, new Highlight(...marks));
}

/** Svelte action: keeps the words of `search` marked in `node` as its rows change. */
export function highlightSearch(node: HTMLElement, search: string) {
  let words = searchWords(search);
  let frame = 0;
  const schedule = () => {
    cancelAnimationFrame(frame);
    frame = requestAnimationFrame(() => paint(node, words));
  };
  const observer = new MutationObserver(schedule);
  observer.observe(node, { childList: true, subtree: true, characterData: true });
  schedule();
  return {
    update(next: string) {
      words = searchWords(next);
      schedule();
    },
    destroy() {
      cancelAnimationFrame(frame);
      observer.disconnect();
      if (supported()) CSS.highlights.delete(NAME);
    },
  };
}
