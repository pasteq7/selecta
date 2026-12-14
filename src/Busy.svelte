<script lang="ts">
  /**
   * The app's one "working on it" mark: the splash screen's sliding bar, for waits that have no layout to
   * sketch (where they do, Skeleton fits better). It fades in after 0.2 s, so a quick load shows nothing.
   * The bar takes --busy-color, or the accent; its track takes the surrounding text colour.
   */
  let {
    label = 'Loading',
    text = '',
    size = 'medium',
  }: {
    /** What screen readers announce when no text is shown. */
    label?: string;
    /** A visible caption: under the bar, or beside it when small. */
    text?: string;
    /** small: inline, at a list's end or beside a caption; medium: a panel's body; large: a whole screen. */
    size?: 'small' | 'medium' | 'large';
  } = $props();
</script>

<div class="busy {size}" role="status">
  <i aria-hidden="true"></i>{#if text}<span>{text}</span>{:else}<span class="sr-only">{label}</span>{/if}
</div>

<style>
  .busy {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 12px;
    color: var(--muted);
    font-size: 12px;
    animation: busy-in 0.3s ease 0.2s both;
  }
  .medium {
    padding: 22px 0;
  }
  .large {
    gap: 18px;
    font-size: 15px;
  }
  .small {
    flex-direction: row;
    gap: 8px;
    padding: 6px 0;
    font-size: 11px;
  }
  i {
    position: relative;
    display: block;
    flex: none;
    width: 56px;
    height: 2px;
    border-radius: 2px;
    overflow: hidden;
    background: color-mix(in srgb, currentColor 22%, transparent);
  }
  .small i {
    width: 28px;
  }
  .large i {
    width: 84px;
  }
  i::after {
    content: '';
    position: absolute;
    inset: 0;
    width: 40%;
    border-radius: inherit;
    background: var(--busy-color, var(--accent));
    animation: busy-slide 1.1s ease-in-out infinite;
  }
  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }
  @keyframes busy-in {
    from {
      opacity: 0;
    }
  }
  @keyframes busy-slide {
    from {
      transform: translateX(-100%);
    }
    to {
      transform: translateX(250%);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    i::after {
      left: 30%;
      animation: none;
    }
  }
</style>
