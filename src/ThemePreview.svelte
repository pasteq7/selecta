<script lang="ts">
  import { appearance, PRESETS } from './lib/appearance.svelte';

  // A miniature of the app in one theme's palette: sidebar, a row of covers, the player bar. The palette comes from
  // themes.css through [data-preview]; Custom and Album pass their three colours and let the derived shades follow.
  let { theme }: { theme: string } = $props();

  // A plausible artwork-derived palette for the Album card, which cannot know what will play.
  const ALBUM_SAMPLE = { background: '#2a1f33', text: '#f2e4ec', accent: '#f4a46a' };

  const look = $derived.by(() => {
    if (PRESETS[theme]) return { preview: theme, style: '' };
    const c = theme === 'album' ? ALBUM_SAMPLE : appearance.custom;
    const vars = `--c-bg:${c.background};--c-text:${c.text};--c-accent:${c.accent}`;
    const base = theme === 'custom' && appearance.custom.base && PRESETS[appearance.custom.base];
    // Started from a built-in theme: its other shades, with the custom three on top.
    if (base)
      return {
        preview: appearance.custom.base!,
        style: `--canvas:${c.background};--ink:${c.text};--accent:${c.accent}`,
      };
    return { preview: 'derived', style: vars };
  });
</script>

<div class="mock" class:album={theme === 'album'} data-preview={look.preview} style={look.style} aria-hidden="true">
  <div class="side"><i class="on"></i><i></i><i></i><i></i></div>
  <div class="main">
    <i class="heading"></i>
    <div class="covers"><i></i><i></i><i></i></div>
    <i class="line"></i>
    <i class="line short"></i>
  </div>
  <div class="bar"><i class="art"></i><i class="seek"><b></b></i><i class="play"></i></div>
</div>

<style>
  .mock {
    position: relative;
    display: grid;
    grid-template-columns: 24% 1fr;
    grid-template-rows: 1fr 17%;
    width: 100%;
    aspect-ratio: 16 / 10;
    overflow: hidden;
    background: var(--canvas);
    color: var(--ink);
    border-radius: inherit;
    container-type: inline-size;
  }
  i,
  b {
    display: block;
  }
  .side {
    display: flex;
    flex-direction: column;
    gap: 7cqi;
    padding: 9cqi 5cqi;
    background: var(--field);
    border-right: 1px solid var(--line);
  }
  .side i {
    height: 2.4cqi;
    width: 80%;
    border-radius: 2cqi;
    background: var(--muted);
    opacity: 0.45;
  }
  .side i:nth-child(3) {
    width: 60%;
  }
  .side .on {
    background: var(--accent);
    opacity: 1;
  }
  .main {
    display: flex;
    flex-direction: column;
    gap: 4cqi;
    padding: 7cqi 6cqi;
    min-width: 0;
  }
  .heading {
    height: 4cqi;
    width: 45%;
    border-radius: 2cqi;
    background: var(--ink);
  }
  .covers {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 4cqi;
  }
  .covers i {
    aspect-ratio: 1;
    border-radius: 2.5cqi;
    background: var(--panel);
  }
  /* Album: the covers carry colour, as artwork would. */
  .album .covers i:nth-child(1) {
    background: linear-gradient(135deg, #f4a46a, #c2456e);
  }
  .album .covers i:nth-child(2) {
    background: linear-gradient(135deg, #5b3f8c, #2a1f33);
  }
  .album .covers i:nth-child(3) {
    background: linear-gradient(135deg, #e9d3a8, #8a6f9e);
  }
  .line {
    height: 2.4cqi;
    width: 70%;
    border-radius: 2cqi;
    background: var(--muted);
    opacity: 0.55;
  }
  .line.short {
    width: 40%;
  }
  .bar {
    grid-column: 1 / -1;
    display: flex;
    align-items: center;
    gap: 4cqi;
    padding: 0 5cqi;
    background: var(--panel);
    border-top: 1px solid var(--line);
  }
  .art {
    height: 60%;
    aspect-ratio: 1;
    border-radius: 1.5cqi;
    background: var(--line);
  }
  .album .art {
    background: linear-gradient(135deg, #f4a46a, #c2456e);
  }
  .seek {
    flex: 1;
    height: 1.6cqi;
    border-radius: 1cqi;
    background: var(--line);
    overflow: hidden;
  }
  .seek b {
    width: 42%;
    height: 100%;
    background: var(--accent);
  }
  .play {
    height: 55%;
    aspect-ratio: 1;
    border-radius: 50%;
    background: var(--accent);
  }
</style>
