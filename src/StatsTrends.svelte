<script lang="ts">
  import type { Range, Summary } from './lib/stats';
  import { hours, plural, tzOffset } from './lib/statsFormat';
  import './stats-shared.css';

  // Plays over time (per day or month) and the weekday-by-hour heat map.
  let { data, range, rangeLabel }: { data: Summary; range: Range; rangeLabel: string } = $props();
  // Activity bars: one per day for short ranges (zeros filled in), one per month otherwise.
  const activity = $derived.by(() => {
    if (!data) return [] as { label: string; plays: number; heardMs: number }[];
    if (range === 'week' || range === 'month') {
      const byDay = new Map(data.daily.map((d) => [d.day, d]));
      const count = range === 'week' ? 7 : 30;
      const today = Math.floor((Date.now() / 1000 + tzOffset()) / 86400) * 86400;
      return Array.from({ length: count }, (_, i) => {
        const day = today - (count - 1 - i) * 86400;
        const d = byDay.get(day);
        const label = new Date(day * 1000).toLocaleDateString(undefined, {
          weekday: 'short',
          day: 'numeric',
          month: 'short',
          timeZone: 'UTC',
        });
        return { label, plays: d?.plays ?? 0, heardMs: d?.heardMs ?? 0 };
      });
    }
    return data.monthly.map((m) => {
      const [y, mo] = m.month.split('-').map(Number);
      return {
        label: new Date(y, mo - 1, 1).toLocaleDateString(undefined, { month: 'short', year: 'numeric' }),
        plays: m.plays,
        heardMs: m.heardMs,
      };
    });
  });
  const activityMax = $derived(Math.max(1, ...activity.map((a) => a.plays)));
  const perDay = $derived(range === 'week' || range === 'month');
  const activityHint = $derived.by(() => {
    if (!activity.length) return '';
    const avg = Math.round(activity.reduce((n, a) => n + a.plays, 0) / activity.length);
    return `avg ${avg.toLocaleString()} a ${perDay ? 'day' : 'month'} · peak ${activityMax.toLocaleString()}`;
  });

  const weekdays = [1, 2, 3, 4, 5, 6, 0];
  const heat = $derived.by(() => {
    const grid = new Map<string, number>();
    for (const [d, h, n] of data?.hours ?? []) grid.set(`${d}:${h}`, n);
    return grid;
  });
  const heatMax = $derived(Math.max(1, ...(data?.hours ?? []).map((h) => h[2])));
  const dayName = (d: number, weekday: 'short' | 'narrow' = 'short') =>
    new Date(2024, 0, 7 + d).toLocaleDateString(undefined, { weekday });
  const peak = $derived.by(() => {
    const top = [...(data?.hours ?? [])].sort((a, b) => b[2] - a[2])[0];
    return top ? `${dayName(top[0])} around ${String(top[1]).padStart(2, '0')}:00` : '';
  });
</script>

<div class="row flush">
  <section class="panel wide activity-panel">
    <div class="head">
      <h2>{perDay ? 'Plays per day' : 'Plays per month'}</h2>
      <span class="hint">{activityHint}</span>
    </div>
    <div class="activity" role="img" aria-label={`Plays over the last ${rangeLabel}`}>
      {#each activity as a, i (i)}
        <span class="col" title={`${a.label} · ${plural(a.plays, 'play')} · ${hours(a.heardMs)}`}>
          <span class="fill" style:height={`${a.plays ? Math.max(3, (a.plays / activityMax) * 100) : 0}%`}></span>
        </span>
      {/each}
    </div>
    {#if activity.length}<div class="axis">
        <span>{activity[0].label}</span><span>{activity.at(-1)?.label}</span>
      </div>{/if}
  </section>

  <section class="panel">
    <div class="head">
      <h2>When you listen</h2>
      {#if peak}<span class="hint">Most often {peak}</span>{/if}
    </div>
    <div class="heat" role="img" aria-label="Plays by weekday and hour">
      {#each weekdays as d (d)}
        <span class="day" title={dayName(d)}>{dayName(d, 'narrow')}</span>
        {#each Array.from({ length: 24 }, (_, h) => h) as h (h)}
          {@const n = heat.get(`${d}:${h}`) ?? 0}
          <span
            class="cell"
            class:zero={!n}
            style:opacity={n ? 0.2 + 0.8 * (n / heatMax) : 1}
            title={`${dayName(d)} ${String(h).padStart(2, '0')}:00 · ${plural(n, 'play')}`}
          ></span>
        {/each}
      {/each}
      <span></span>
      {#each [0, 6, 12, 18] as h (h)}<span class="hour" style:grid-column={`${h + 2} / span 6`}>
          {String(h).padStart(2, '0')}
        </span>{/each}
    </div>
  </section>
</div>

<style>
  /* The bars grow to match the heat map beside them. */
  .activity-panel {
    display: flex;
    flex-direction: column;
  }
  .activity {
    flex: 1;
    display: flex;
    align-items: flex-end;
    gap: 3px;
    min-height: 120px;
    border-bottom: 1px solid var(--line);
  }
  .col {
    flex: 1;
    height: 100%;
    display: flex;
    align-items: flex-end;
    min-width: 2px;
  }
  .col:hover .fill {
    filter: brightness(1.2);
  }
  .fill {
    width: 100%;
    border-radius: 3px 3px 0 0;
    background: var(--accent);
  }
  .axis {
    display: flex;
    justify-content: space-between;
    margin-top: 8px;
    font-size: 11px;
    color: var(--muted);
  }
  .heat {
    display: grid;
    grid-template-columns: 14px repeat(24, minmax(0, 1fr));
    gap: 3px;
  }
  .day,
  .hour {
    font-size: 10px;
    line-height: 13px;
    color: var(--muted);
  }
  .hour {
    margin-top: 3px;
  }
  .cell {
    height: 13px;
    border-radius: 2px;
    background: var(--accent);
  }
  .cell.zero {
    background: var(--panel);
  }
</style>
