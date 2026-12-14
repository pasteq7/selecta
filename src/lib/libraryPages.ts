import { invoke } from '@tauri-apps/api/core';
import { errorCode, type Page, type Request } from './types';

/** The library changed under a revisioned request; reload and ask again. */
export const libraryChanged = (error: unknown) => errorCode(error) === 'STALE';

// Restart a bounded window after a concurrent write. Never concatenate pages
// from different snapshots, and never turn an ordinary background write into
// a permanent Retry state. A caller with an explicit revision owns its retry.
export async function libraryWindow(request: Request, count: number, cancelled: () => boolean): Promise<Page> {
  for (let attempt = 0; ; attempt++) {
    try {
      const first = await invoke<Page>('browse_library', { request });
      const tracks = [...first.tracks],
        groups = [...first.groups];
      while (
        !cancelled() &&
        (tracks.length || groups.length) < count &&
        request.offset + (tracks.length || groups.length) < first.total
      ) {
        const next = await invoke<Page>('browse_library', {
          request: {
            ...request,
            offset: request.offset + (tracks.length || groups.length),
            revision: first.revision,
            limit: Math.min(200, count - (tracks.length || groups.length)),
          },
        });
        if (!next.tracks.length && !next.groups.length) break;
        tracks.push(...next.tracks);
        groups.push(...next.groups);
      }
      return { ...first, tracks, groups };
    } catch (error) {
      if (cancelled() || !libraryChanged(error) || request.revision !== null || attempt >= 2) throw error;
    }
  }
}
