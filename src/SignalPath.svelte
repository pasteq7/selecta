<script lang="ts">
  import { onMount } from 'svelte';
  import Icon from './Icon.svelte';
  import type { Session } from './lib/types';
  let { session, onclose }: { session: Session | null; onclose: () => void } = $props();
  let modal: HTMLDialogElement;

  type Params = { samplerate?: number; format?: string; channels?: string; 'channel-count'?: number };
  const asParams = (v: unknown): Params | null => (v && typeof v === 'object' ? (v as Params) : null);
  const khz = (hz: number) => `${+(hz / 1000).toFixed(3)} kHz`;
  const layout = (p: Params | null, fallback = 0) => p?.channels || (fallback ? `${fallback} ch` : '—');
  const base = (f?: string) => (f ?? '').replace(/p$/, '');

  const track = $derived(session?.current ?? null);
  const dsd = $derived(!!track && ['dsf', 'dff'].includes(track.format.toLowerCase()));
  const source = $derived(asParams(session?.player.sourceParams));
  const output = $derived(asParams(session?.player.audioParams));
  const playing = $derived(!!track && !!session?.player.running && !!source);

  // Stages Selecta itself puts between the decoder and the device.
  const stages = $derived.by(() => {
    if (!session) return [] as string[];
    const out: string[] = [];
    if (session.muted) out.push('Muted');
    // Direct output keeps volume at 100% and bypasses everything below.
    if (session.direct) return out;
    if (session.equalizerEnabled) out.push('Equalizer');
    const stereo = (source?.['channel-count'] ?? 0) === 2;
    if (session.crossfeed !== 'off' && stereo) out.push(`Crossfeed (${session.crossfeed})`);
    if (session.gain !== 'off')
      out.push(
        `ReplayGain (${[
          session.gain,
          session.gainPreamp && `preamp ${session.gainPreamp > 0 ? '+' : ''}${session.gainPreamp} dB`,
          !session.gainClip && 'clipping allowed',
        ]
          .filter(Boolean)
          .join(', ')})`
      );
    if (!session.muted && session.volume < 100) out.push(`Software volume ${session.volume}%`);
    if (session.fadeSecs > 0 && !session.gapless) out.push(`Fade between tracks (${session.fadeSecs} s)`);
    if (session.outputRate) out.push(`Fixed output rate ${khz(session.outputRate)}`);
    return out;
  });
  const resampled = $derived(!!source?.samplerate && !!output?.samplerate && source.samplerate !== output.samplerate);
  const remixed = $derived(!!source?.channels && !!output?.channels && source.channels !== output.channels);
  const reformatted = $derived(!!source?.format && !!output?.format && base(source.format) !== base(output.format));
  // A fixed rate shows up below as the actual resample (or none when the track already has that rate).
  const changes = $derived([
    ...stages.filter((s) => !s.startsWith('Fixed output rate')),
    ...(resampled ? [`Resampled ${khz(source!.samplerate!)} → ${khz(output!.samplerate!)}`] : []),
    ...(remixed ? [`Channels ${source!.channels} → ${output!.channels}`] : []),
  ]);

  const join = (...p: (string | number | false | null | undefined)[]) => p.filter(Boolean).join(' · ');
  const fileRate = $derived(
    track?.sampleRate ? (dsd ? `DSD${Math.round(track.sampleRate / 44100)}` : khz(track.sampleRate)) : null
  );
  const pcm = (p: Params | null) =>
    join(
      p?.samplerate ? khz(p.samplerate) : null,
      p?.format,
      layout(p, p?.['channel-count']) !== '—' && layout(p, p?.['channel-count'])
    );

  onMount(() => modal.showModal());
</script>

<dialog
  class="signal"
  bind:this={modal}
  aria-labelledby="signal-title"
  oncancel={(e) => {
    e.preventDefault();
    onclose();
  }}
  onclick={(e) => {
    if (e.target === modal) {
      const r = modal.getBoundingClientRect();
      if (e.clientX < r.left || e.clientX > r.right || e.clientY < r.top || e.clientY > r.bottom) onclose();
    }
  }}
  onkeydown={(e) => {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      onclose();
    }
  }}
>
  <header>
    <h2 id="signal-title"><Icon name="activity" size={14} />Signal path</h2>
    <button class="close" aria-label="Close signal path" onclick={onclose}>×</button>
  </header>
  {#if !playing || !track}
    <p class="idle" role="status">Start a track to see how it reaches the output.</p>
  {:else}
    <p class="verdict" class:clean={!changes.length}>
      <i></i>{changes.length ? 'Modified before the device' : 'Unmodified'}
    </p>
    <ol>
      <li>
        <h3>File</h3>
        <p>
          {join(track.format.toUpperCase(), fileRate, track.bitDepth ? `${track.bitDepth}-bit` : null, track.channels)}
        </p>
        <small>{join(session?.player.codec, track.bitrate ? `${track.bitrate} kbps` : null)}</small>
      </li>
      <li>
        <h3>Decoder</h3>
        <p>{pcm(source) || '—'}</p>
      </li>
      {#if stages.length}
        <li>
          <h3>Processing</h3>
          <p>{stages.join(' · ')}</p>
        </li>
      {/if}
      <li>
        <h3>Output</h3>
        <p>{pcm(output) || '—'}</p>
        <small>
          {join(
            session?.player.output,
            session?.player.device,
            session?.player.exclusiveRequested ? 'Exclusive' : 'Shared',
            session?.direct && 'Direct'
          )}
        </small>
      </li>
    </ol>
    {#if changes.length}<p class="changes">{changes.join(' · ')}</p>{/if}
    <details class="notes">
      <summary>About</summary>
      {#if !changes.length}<p>
          {session?.direct && session.player.exclusiveRequested
            ? 'Exclusive mode: the driver should get the decoded samples as they are.'
            : session?.direct
              ? 'Shared mode still passes through the Windows mixer; request exclusive mode to bypass it.'
              : ''}{reformatted ? ` Sample format converted (${source?.format} → ${output?.format}).` : ''}
        </p>{/if}
      {#if dsd}<p>
          DSD is converted to PCM by the decoder (one eighth of its rate) before any processing. Native DSD and DoP are
          not supported.
        </p>{/if}
      <p>
        This is what the player engine reports. It can't see past the driver: shared mode goes through the Windows
        mixer, which may resample, and exclusive mode is only a request. Not a bit-perfect guarantee.
      </p>
    </details>
  {/if}
</dialog>

<style>
  .signal {
    box-sizing: border-box;
    width: min(380px, calc(100vw / var(--font-scale, 1) - 16px));
    max-height: calc(100vh / var(--font-scale, 1) - 16px);
    padding: 14px 16px 12px;
    border: 1px solid var(--line);
    border-radius: 14px;
    background: var(--panel);
    color: var(--ink);
    box-shadow: 0 20px 70px #0006;
    overflow: auto;
    overscroll-behavior: contain;
  }
  .signal::backdrop {
    background: #0b0919a6;
    backdrop-filter: blur(6px);
  }
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin-bottom: 4px;
  }
  h2 {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    font-weight: 500;
    color: var(--muted);
    margin: 0;
  }
  .close {
    font: inherit;
    font-size: 16px;
    line-height: 1;
    width: 22px;
    height: 22px;
    padding: 0;
    background: transparent;
    border: 0;
    color: var(--muted);
    cursor: pointer;
  }
  .close:hover {
    color: var(--ink);
  }
  .verdict {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0 0 12px;
    font-size: 17px;
    font-weight: 600;
  }
  .verdict i {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--muted);
  }
  .verdict.clean i {
    background: var(--accent);
  }
  ol {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  ol > li {
    display: grid;
    grid-template-columns: 76px 1fr;
    column-gap: 10px;
    padding: 7px 0;
    border-top: 1px solid var(--line);
    font-size: 12px;
    line-height: 1.4;
  }
  h3 {
    grid-row: span 2;
    margin: 1px 0 0;
    font-size: 11px;
    font-weight: 500;
    color: var(--muted);
  }
  ol p {
    margin: 0;
    font-variant-numeric: tabular-nums;
    overflow-wrap: anywhere;
  }
  small {
    grid-column: 2;
    color: var(--muted);
    font-size: 11px;
    overflow-wrap: anywhere;
  }
  small:empty {
    display: none;
  }
  .changes,
  .idle {
    margin: 0;
    font-size: 12px;
    color: var(--muted);
  }
  .changes {
    padding-top: 7px;
    border-top: 1px solid var(--line);
  }
  .notes {
    margin-top: 8px;
    font-size: 10px;
    line-height: 1.5;
    color: var(--muted);
  }
  .notes summary {
    cursor: pointer;
    width: max-content;
  }
  .notes p {
    margin: 4px 0 0;
  }
</style>
