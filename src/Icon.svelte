<script module lang="ts">
  let nextMask = 0;
</script>

<script lang="ts">
  let { name, size = 20, filled = false }: { name: string; size?: number; filled?: boolean } = $props();
  const maskId = `icon-mask-${nextMask++}`;
  // Two overlapping hearts (Liked only): the app heart, shrunk and offset.
  const heartAt = (x: number, y: number) => `translate(${x} ${y}) scale(0.62) translate(-12 -12.7)`;
  const backHeart = heartAt(9, 9.6);
  const frontHeart = heartAt(15, 15);
  const paths: Record<string, string> = {
    play: 'm9 5 11 7-11 7Z',
    heart: 'M19.5 13.6 12 21l-7.5-7.4A4.9 4.9 0 0 1 12 6.5a4.9 4.9 0 0 1 7.5 7.1Z',
    sparkle:
      'M12 3l1.8 5.2L19 10l-5.2 1.8L12 17l-1.8-5.2L5 10l5.2-1.8ZM19 16l.7 1.8 1.8.7-1.8.7L19 21l-.7-1.8-1.8-.7 1.8-.7Z',
    headphones: 'M4 18v-5a8 8 0 0 1 16 0v5M4 15h3v6H5a1 1 0 0 1-1-1ZM20 15h-3v6h2a1 1 0 0 0 1-1Z',
    more: 'M5 11.5h.5v.5H5ZM11.75 11.5h.5v.5h-.5ZM18.5 11.5h.5v.5h-.5Z',
    external: 'M14 4h6v6M10 14 20 4M18 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h5',
    stop: 'M7 7h10v10H7Z',
    sliders: 'M4 20v-6M4 10V4M12 20v-8M12 8V4M20 20v-4M20 12V4M2 14h4M10 8h4M18 16h4',
    info: 'M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18ZM12 16v-5M12 8h.01',
    refresh: 'M20 12a8 8 0 1 1-2.3-5.7L20 8.5M20 4v4.5h-4.5',
    pause: 'M8 5v14M16 5v14',
    previous: 'M5 5v14M19 5 8 12l11 7Z',
    next: 'M19 5v14M5 5l11 7-11 7Z',
    shuffle: 'm17 3 4 4-4 4M3 17l4-4M3 7h4l10 10h4M13 7h8m-4 6 4 4-4 4',
    repeat: 'm17 2 4 4-4 4M3 11V9a3 3 0 0 1 3-3h15M7 22l-4-4 4-4m14-1v2a3 3 0 0 1-3 3H3',
    equalizer: 'M5 3v4m0 4v10M2 7h6v4H2ZM12 3v10m0 4v4M9 13h6v4H9ZM19 3v2m0 4v12M16 5h6v4h-6Z',
    volume: 'm11 4-6 4H2v8h3l6 4ZM15 8a6 6 0 0 1 0 8m3-11a10 10 0 0 1 0 14',
    muted: 'm11 4-6 4H2v8h3l6 4ZM16 9l6 6m0-6-6 6',
    queue: 'M9 6h12M9 12h12M9 18h12M3 6h1M3 12h1M3 18h1',
    lyrics: 'M3 6h11M3 11h11M3 16h6M19 4v12M19 4l2 1M19 16a2.5 2.5 0 1 1-2.5-2.5H19',
    layout: 'M3 3h18v18H3ZM9 3v18M9 10h12',
    settings: 'M9 3h6l1 3 3 1 2 5-2 5-3 1-1 3H9l-1-3-3-1-2-5 2-5 3-1ZM15 12a3 3 0 1 0-6 0 3 3 0 0 0 6 0',
    activity: 'M12 3a6 6 0 0 0-6 6v5l-2 3h16l-2-3V9a6 6 0 0 0-6-6ZM10 21h4',
    box: 'm12 2 10 5-10 5L2 7Zm-10 5v10l10 5 10-5V7M12 12v10M7 4.5l10 5',
    expand: 'M15 3h6v6M9 21H3v-6M21 3l-7 7M3 21l7-7',
    collapse: 'M14 4v6h6M10 20v-6H4M14 10l7-7M3 21l7-7',
    close: 'M6 6l12 12M18 6 6 18',
    check: 'm5 12.5 4.5 4.5L19 7.5',
    ban: 'M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18ZM5.6 5.6l12.8 12.8',
    import: 'M12 3v12M7 10l5 5 5-5M4 15v4a1 1 0 0 0 1 1h14a1 1 0 0 0 1-1v-4',
    edit: 'M4 20h4L19 9l-4-4L4 16zM13 7l4 4',
    plus: 'M12 5v14M5 12h14',
    back: 'M19 12H5M11 6l-6 6 6 6',
    forward: 'm10 7 5 5-5 5',
    pin: 'M12 17v5M9 4h6M10 4v6l-3 4v3h10v-3l-3-4V4',
    flame: 'M12.5 3c.4 3.6 5.5 5.8 5.5 11a6 6 0 0 1-12 0c0-2.3 1.1-4 2.6-5.2.2 1.7.9 2.8 2 3.2C10 8.6 10.7 5.2 12.5 3Z',
    folder: 'M3 7a2 2 0 0 1 2-2h4l2 2.5h8a2 2 0 0 1 2 2V17a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2Z',
    library:
      'M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18ZM12 14.5a2.5 2.5 0 1 0 0-5 2.5 2.5 0 0 0 0 5ZM6.5 12A5.5 5.5 0 0 1 12 6.5',
    playlists: 'M3 6h14M3 11h9M3 16h6M14 12.5l7 4.5-7 4.5Z',
    clock: 'M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18ZM12 7v5l3.5 2',
    stats: 'M3 20h18M7 16v-4M12 16V5M17 16V9',
    compass: 'M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18ZM15.8 8.2l-2.3 5.3-5.3 2.3 2.3-5.3Z',
    bookmark: 'M7 3.5h10a1 1 0 0 1 1 1V20l-6-4.5L6 20V4.5a1 1 0 0 1 1-1Z',
    phone:
      'M8 2.5h8A1.5 1.5 0 0 1 17.5 4v16a1.5 1.5 0 0 1-1.5 1.5H8A1.5 1.5 0 0 1 6.5 20V4A1.5 1.5 0 0 1 8 2.5ZM11 18.5h2',
    search: 'M21 21l-5-5M18 10a8 8 0 1 0-16 0 8 8 0 0 0 16 0',
  };
</script>

<svg
  width={size}
  height={size}
  viewBox="0 0 24 24"
  fill="none"
  stroke="currentColor"
  stroke-width="1.6"
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
>
  {#if name === 'liked-only'}
    <defs>
      <mask id={maskId} maskUnits="userSpaceOnUse" x="0" y="0" width="24" height="24">
        <rect width="24" height="24" fill="white" />
        <path
          d={paths.heart}
          transform={frontHeart}
          fill="black"
          stroke="black"
          stroke-width="4"
          vector-effect="non-scaling-stroke"
        />
      </mask>
    </defs>
    <g mask="url(#{maskId})">
      <path d={paths.heart} transform={backHeart} vector-effect="non-scaling-stroke" />
    </g>
    <path
      d={paths.heart}
      transform={frontHeart}
      fill={filled ? 'currentColor' : 'none'}
      vector-effect="non-scaling-stroke"
    />
  {:else}
    <path d={paths[name] ?? paths.queue} fill={filled && name === 'heart' ? 'currentColor' : undefined} />
  {/if}
</svg>
