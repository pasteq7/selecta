import { invoke } from '@tauri-apps/api/core';
import { artworkStats } from './lib/thumbnails';
import { chrome, collectionView } from './verifyMinimal';
import { emptyFilter, type Page } from './lib/types';
const delay = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms));
function require(value: unknown, label: string): asserts value {
  if (!value) throw new Error(label);
}
async function until(check: () => boolean, label: string) {
  const end = performance.now() + 20000;
  while (!check()) {
    if (performance.now() > end) throw new Error(label);
    await delay(10);
  }
}
export async function verifyArtwork() {
  const longTasks: number[] = [];
  const observer = new PerformanceObserver((list) => {
    for (const entry of list.getEntries()) longTasks.push(entry.duration);
  });
  observer.observe({ type: 'longtask', buffered: false });
  const samples: { action: string; ms: number; visible: number }[] = [];
  function visibleCovers() {
    const bounds = document.querySelector('.results')!.getBoundingClientRect();
    return [...document.querySelectorAll<HTMLElement>('.album-cover')].filter((node) => {
      const r = node.getBoundingClientRect();
      return r.bottom > bounds.top && r.top < bounds.bottom && r.right > bounds.left && r.left < bounds.right;
    });
  }
  async function settled(action: string, start: number) {
    await until(
      () =>
        document.querySelector('.collection')?.getAttribute('aria-busy') === 'false' &&
        visibleCovers().length > 0 &&
        visibleCovers().every((node) => {
          const image = node.querySelector('img');
          return image?.complete && image.naturalWidth > 0;
        }),
      action + ' visible artwork'
    );
    await new Promise<void>((resolve) => requestAnimationFrame(() => requestAnimationFrame(() => resolve())));
    samples.push({ action, ms: performance.now() - start, visible: visibleCovers().length });
  }
  let start = performance.now();
  collectionView('Albums');
  await settled('first grid / generated disk cache', start);
  const scroller = document.querySelector<HTMLElement>('.results')!;
  const originalScale = document.documentElement.style.getPropertyValue('--font-scale');
  for (const fraction of [0.35, 0.7, 1, 0.5, 0]) {
    start = performance.now();
    scroller.scrollTop = Math.floor((scroller.scrollHeight - scroller.clientHeight) * fraction);
    await delay(20);
    await settled('scroll ' + fraction, start);
    require(document.querySelectorAll('.album-cover').length <= 150, 'Collection DOM stays bounded');
  }
  const viewport = scroller.getBoundingClientRect();
  const farTiles = [...document.querySelectorAll<HTMLElement>('.album-cover')].filter((node) => {
    const r = node.getBoundingClientRect();
    return r.top > viewport.bottom + 400 || r.bottom < viewport.top - 400;
  });
  require(farTiles.every((node) => !node.querySelector('img')), 'Far offscreen tiles release their image elements');
  // Retain more than one native page and an expanded album while two genuine
  // background revisions arrive. Neither a loading flash nor a reveal is allowed.
  scroller.scrollTop = scroller.scrollHeight;
  await until(() => Number(scroller.dataset.loadedCount) >= 100, 'Multiple retained collection pages');
  const covers = [...document.querySelectorAll<HTMLButtonElement>('.album-cover')];
  covers[60].click();
  await until(() => !!document.querySelector('.album-track'), 'Expanded album before background updates');
  await delay(600);
  scroller.scrollTop = Math.floor((scroller.scrollHeight - scroller.clientHeight) * 0.4);
  await delay(400);
  const before = {
    top: scroller.scrollTop,
    count: scroller.dataset.loadedCount,
    offset: scroller.dataset.loadedOffset,
    album: document.querySelector<HTMLElement>('.album-cover.expanded')?.dataset.key,
  };
  const retainedNodes = [...document.querySelectorAll('.album-cover')];
  let loadingFlashes = 0;
  const changes = new MutationObserver(() => {
    if (document.querySelector('.collection')?.getAttribute('aria-busy') === 'true') loadingFlashes++;
  });
  changes.observe(document.querySelector('.collection')!, { attributes: true, attributeFilter: ['aria-busy'] });
  const tracks = await invoke<Page>('browse_library', {
    request: {
      requestId: 220,
      filter: emptyFilter(),
      view: 'tracks',
      sort: 'album',
      descending: false,
      offset: 0,
      limit: 1,
      revision: null,
    },
  });
  for (const liked of [true, false]) {
    const result = await invoke<{ revision: number }>('collection_action', {
      action: { kind: 'like', id: tracks.tracks[0].id, liked },
    });
    await until(
      () => Number(scroller.dataset.libraryRevision) >= result.revision,
      'Silent background revision applied'
    );
    await delay(6000);
    require(Math.abs(scroller.scrollTop - before.top) <= 2, 'Background update preserves manual scroll');
    require(scroller.dataset.loadedCount === before.count &&
      scroller.dataset.loadedOffset === before.offset, 'Background update preserves retained pages');
    require(document.querySelector<HTMLElement>('.album-cover.expanded')?.dataset.key ===
      before.album, 'Background update preserves expanded album');
    require(retainedNodes.every((node) => node.isConnected), 'Background update retains cover elements');
  }
  changes.disconnect();
  require(loadingFlashes === 0, 'Background revisions never flash a loading state');
  const backgroundRefresh = {
    ...before,
    afterTop: scroller.scrollTop,
    loadingFlashes,
    updates: 2,
    observationMs: 12000,
  };
  // Change genre rapidly: superseded queued covers must not starve the current viewport.
  await chrome('sidebar', true);
  const findGenre = document.querySelector<HTMLInputElement>('[aria-label="Find genre"]')!;
  findGenre.value = '';
  findGenre.dispatchEvent(new Event('input', { bubbles: true }));
  await until(
    () => document.querySelectorAll('.genre-name[data-genre]').length >= 2,
    'Generated genres are actually available'
  );
  const genres = [...document.querySelectorAll<HTMLButtonElement>('.genre-name[data-genre]')];
  require(genres.length >= 2, 'Rapid switching requires at least two real genres');
  for (let i = 0; i < 8; i++) {
    genres[i % genres.length].click();
    await delay(140);
  }
  start = performance.now();
  await settled('rapid genre switches', start);
  const first = visibleCovers()[0];
  first.click();
  await until(() => !!document.querySelector('.expanded-art img'), 'Expanded artwork');
  const initial = document.querySelector<HTMLImageElement>('.expanded-art img')!.src;
  document.documentElement.style.setProperty('--font-scale', '1.6');
  await delay(80);
  await until(() => {
    const image = document.querySelector<HTMLImageElement>('.expanded-art img');
    return (
      !!image?.complete && image.naturalWidth >= Math.min(1024, image.getBoundingClientRect().width * devicePixelRatio)
    );
  }, 'Expanded physical pixel quality after text scaling');
  const expanded = document.querySelector<HTMLImageElement>('.expanded-art img')!;
  const quality = {
    before: initial,
    after: expanded.src,
    width: expanded.naturalWidth,
    physicalWidth: expanded.getBoundingClientRect().width * devicePixelRatio,
  };
  require(!expanded.src.startsWith('data:'), 'Native image bytes replace base64 IPC');
  require(visibleCovers().every((node) => {
    const image = node.querySelector('img');
    return !image || image.naturalWidth <= 768;
  }), 'Grid receives bounded display-sized thumbnails');
  document.documentElement.style.setProperty('--font-scale', originalScale || '1');
  await delay(200);
  const stats = artworkStats();
  require(stats.decodedBytes <= 64 * 1024 * 1024 &&
    stats.cached <= 512 &&
    stats.active <= 6, 'Artwork retained decode memory/admission remain bounded');
  const session = await invoke<{ selectionCount: number }>('library_player');
  require(session.selectionCount === 0, 'Artwork browsing never changes playback');
  await chrome('sidebar', false);
  observer.disconnect();
  return {
    samples,
    quality,
    stats,
    backgroundRefresh,
    farTilesReleased: farTiles.length,
    longTasksMs: longTasks,
    qualification:
      'Hidden native WebView2 image decode and two animation frames; foreground paint and OS disk-cache eviction are not attested.',
  };
}
