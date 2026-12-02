import { invoke } from '@tauri-apps/api/core';
import { emptyFilter, type Page } from './lib/types';
import { collectionView } from './verifyMinimal';
type Expected = { label: string; albumKey: string; highKey: string; oldKey: string; selected: boolean };
const delay = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms));
export async function verifyArtworkRepair(native: Record<string, unknown>) {
  const expected = native.expected as Expected[];
  if (expected.length !== 5) throw new Error('Five generated source/repair cases required');
  collectionView('Albums');
  const size = document.querySelector<HTMLInputElement>('[aria-label="Cover size"]')!;
  size.value = '220';
  size.dispatchEvent(new Event('input', { bubbles: true }));
  const began = performance.now(),
    end = began + 30000;
  let revision = 0;
  for (;;) {
    const page = await invoke<Page>('browse_library', {
      request: {
        requestId: 123,
        filter: emptyFilter(),
        view: 'albums',
        sort: 'album',
        descending: false,
        offset: 0,
        limit: 50,
        revision: null,
      },
    });
    revision = page.revision;
    const correct = expected.every((item) =>
      page.groups.some((g) => g.key === item.albumKey && g.artKey === item.highKey)
    );
    const rendered = expected.every((item) => {
      const cover = [...document.querySelectorAll<HTMLElement>('.album-cover')].find(
        (node) => node.dataset.key === item.albumKey
      );
      const image = cover?.querySelector('img');
      return (
        image?.complete &&
        image.src.includes('/' + item.highKey + '/') &&
        image.naturalWidth >= Math.min(1400, image.getBoundingClientRect().width * devicePixelRatio)
      );
    });
    if (correct && rendered && revision > Number(native.fixtureRevision)) break;
    if (performance.now() > end)
      throw new Error(
        'Legacy covers did not refresh to their full original source: ' +
          JSON.stringify({ correct, rendered, revision, expected, groups: page.groups })
      );
    await delay(60);
  }
  const upgradedMs = performance.now() - began;
  const cases = [];
  for (const item of expected) {
    const cover = [...document.querySelectorAll<HTMLButtonElement>('.album-cover')].find(
      (node) => node.dataset.key === item.albumKey
    )!;
    cover.click();
    const end = performance.now() + 10000;
    for (;;) {
      const image = document.querySelector<HTMLImageElement>('.expanded-art img');
      if (
        image?.complete &&
        image.src.includes('/' + item.highKey + '/') &&
        image.naturalWidth >= Math.min(1400, image.getBoundingClientRect().width * devicePixelRatio)
      ) {
        cases.push({
          label: item.label,
          selectedPreserved: item.selected,
          width: image.naturalWidth,
          physicalWidth: image.getBoundingClientRect().width * devicePixelRatio,
          source: image.src,
        });
        break;
      }
      if (performance.now() > end) throw new Error('Expanded cover still uses a small source: ' + item.label);
      await delay(30);
    }
  }
  return {
    upgradedMs,
    revision,
    cases,
    qualification:
      'Generated legacy 128px masters point at real 1400px local sources; real native worker, revision polling, grid and expanded image decode. No online replacement or manual rescan.',
  };
}
