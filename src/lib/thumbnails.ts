import { convertFileSrc } from '@tauri-apps/api/core';

export const artworkSizes = [192, 384, 768, 1024] as const;
export function artworkSize(pixels: number): number {
  return artworkSizes.find((size) => size >= Math.ceil(pixels)) ?? 1024;
}
type Consumer = { priority: number; ready: (url: string) => void; failed?: () => void };
type Pending = { url: string; consumers: Set<Consumer>; running: boolean };
type Cached = { image: HTMLImageElement; bytes: number };
const cache = new Map<string, Cached>();
const pending = new Map<string, Pending>();
const memoryBudget = 64 * 1024 * 1024;
let memory = 0,
  active = 0,
  scheduled = false;
// Bounded cache and queue counts, read by scripts/verify-artwork-scheduler.mjs.
export function artworkStats() {
  return {
    cached: cache.size,
    decodedBytes: memory,
    active,
    pending: pending.size,
    queued: [...pending.values()].filter((entry) => !entry.running).length,
  };
}
function schedule() {
  if (scheduled) return;
  scheduled = true;
  queueMicrotask(() => {
    scheduled = false;
    pump();
  });
}
function pump() {
  while (active < 6) {
    let next: Pending | undefined,
      priority = -1;
    for (const entry of pending.values()) {
      if (entry.running) continue;
      const rank = Math.max(...[...entry.consumers].map((c) => c.priority));
      if (rank > priority) {
        next = entry;
        priority = rank;
      }
    }
    // Reserve capacity for newly visible images while prefetching nearby rows.
    if (!next || (priority === 0 && active >= 2)) return;
    const entry = next;
    entry.running = true;
    active++;
    const image = new Image();
    image.decoding = 'async';
    image.fetchPriority = priority > 0 ? 'high' : 'low';
    image.src = entry.url;
    void image
      .decode()
      .then(() => {
        const bytes = image.naturalWidth * image.naturalHeight * 4;
        cache.set(entry.url, { image, bytes });
        memory += bytes;
        while ((memory > memoryBudget || cache.size > 512) && cache.size > 1) {
          const oldest = cache.keys().next().value!;
          memory -= cache.get(oldest)!.bytes;
          cache.delete(oldest);
        }
        for (const consumer of entry.consumers) consumer.ready(entry.url);
      })
      .catch(() => {
        // A missing/offline image keeps its honest placeholder.
        for (const consumer of entry.consumers) consumer.failed?.();
      })
      .finally(() => {
        pending.delete(entry.url);
        active--;
        schedule();
      });
  }
}
export function thumbnail(
  key: string,
  size: number,
  priority: number,
  ready: (url: string) => void,
  failed?: () => void
): () => void {
  if (!/^[a-f0-9]{64}$/.test(key) || !artworkSizes.some((value) => value === size)) return () => {};
  const url = `${convertFileSrc('v1', 'selecta-art')}/${key}/${size}`;
  const hit = cache.get(url);
  if (hit) {
    cache.delete(url);
    cache.set(url, hit);
    ready(url);
    return () => {};
  }
  let entry = pending.get(url);
  if (!entry) {
    entry = { url, consumers: new Set(), running: false };
    pending.set(url, entry);
  }
  const consumer = { priority, ready, failed };
  entry.consumers.add(consumer);
  schedule();
  return () => {
    entry.consumers.delete(consumer);
    if (!entry.running && entry.consumers.size === 0) pending.delete(url);
  };
}

// Warm the cache for an image about to be shown at `cssPixels` (e.g. the Theater cover for the playing track), so
// it is decoded and ready the moment its element mounts. Low priority; returns the cancel.
export function prefetchArtwork(key: string, cssPixels: number): () => void {
  return thumbnail(key, artworkSize(cssPixels * devicePixelRatio), 0, () => {});
}

// Calls `done` once `key` is decoded at `cssPixels` (or has failed to load), at once when it already is, so a cover
// can stay on the old art until the new one can replace it without a blank frame. High priority; returns the cancel.
export function whenArtworkReady(key: string, cssPixels: number, done: () => void): () => void {
  if (!/^[a-f0-9]{64}$/.test(key)) {
    done();
    return () => {};
  }
  return thumbnail(key, artworkSize(cssPixels * devicePixelRatio), 1, done, done);
}

/** URL of the largest already-decoded size of `key`, if any. */
export function largestCachedArtwork(key: string): string | null {
  for (const size of [...artworkSizes].reverse()) {
    const url = `${convertFileSrc('v1', 'selecta-art')}/${key}/${size}`;
    if (cache.has(url)) return url;
  }
  return null;
}

/** URL of the best copy of `key` that can be painted at once: the largest decoded size, else one already on the page
 *  (the cache may have dropped it since). Theater opens with it: the page does not render while a view transition sets
 *  up, so an image that still has to load would miss the first frame. */
export function readyArtwork(key: string): string | null {
  const cached = largestCachedArtwork(key);
  if (cached || !/^[a-f0-9]{64}$/.test(key)) return cached;
  const shown = [...document.querySelectorAll<HTMLImageElement>(`img[src*="/${key}/"]`)]
    .filter((img) => img.complete && img.naturalWidth)
    .sort((a, b) => b.naturalWidth - a.naturalWidth);
  return shown[0]?.src ?? null;
}

// Share observers per scrolling surface. A root at the collection scroller
// lets rootMargin actually prefetch beyond its clip, rather than the window's.
type Watcher = (near: boolean, visible: boolean) => void;
const watchers = new Map<Element, { notify: Watcher; near: boolean; visible: boolean }>();
type Observers = { nearby: IntersectionObserver; viewport: IntersectionObserver; count: number };
const surfaces = new Map<Element | null, Observers>();
export function observeArtwork(node: Element, notify: Watcher): () => void {
  function entries(changes: IntersectionObserverEntry[], field: 'near' | 'visible') {
    for (const change of changes) {
      const state = watchers.get(change.target);
      if (!state) continue;
      state[field] = change.isIntersecting;
      state.notify(state.near || state.visible, state.visible);
    }
  }
  const root = node.closest('.results');
  let observers = surfaces.get(root);
  if (!observers) {
    observers = {
      nearby: new IntersectionObserver((changes) => entries(changes, 'near'), { root, rootMargin: '300px 0px' }),
      viewport: new IntersectionObserver((changes) => entries(changes, 'visible'), { root }),
      count: 0,
    };
    surfaces.set(root, observers);
  }
  const pool = observers;
  pool.count++;
  watchers.set(node, { notify, near: false, visible: false });
  pool.nearby.observe(node);
  pool.viewport.observe(node);
  return () => {
    watchers.delete(node);
    pool.nearby.unobserve(node);
    pool.viewport.unobserve(node);
    if (--pool.count === 0) {
      pool.nearby.disconnect();
      pool.viewport.disconnect();
      surfaces.delete(root);
    }
  };
}

const measurements = new Map<Element, (pixels: number) => void>();
const dirty = new Set<Element>();
let sizing: ResizeObserver | undefined,
  scale: MutationObserver | undefined,
  measureFrame = 0;
function measureSoon(node?: Element) {
  if (node) dirty.add(node);
  else for (const element of measurements.keys()) dirty.add(element);
  if (measureFrame) return;
  measureFrame = requestAnimationFrame(() => {
    measureFrame = 0;
    for (const element of dirty) {
      const notify = measurements.get(element);
      if (!notify) continue;
      const rect = element.getBoundingClientRect();
      notify(Math.max(rect.width, rect.height) * devicePixelRatio);
    }
    dirty.clear();
  });
}
export function measureArtwork(node: Element, notify: (pixels: number) => void): () => void {
  if (!sizing) {
    sizing = new ResizeObserver((entries) => {
      for (const entry of entries) measureSoon(entry.target);
    });
    scale = new MutationObserver(() => measureSoon());
    scale.observe(document.documentElement, { attributes: true, attributeFilter: ['style'] });
    window.addEventListener('resize', () => measureSoon());
  }
  measurements.set(node, notify);
  sizing.observe(node);
  measureSoon(node);
  return () => {
    measurements.delete(node);
    dirty.delete(node);
    sizing!.unobserve(node);
  };
}
