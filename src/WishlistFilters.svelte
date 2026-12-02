<script lang="ts">
  import './discovery-shared.css';

  // Wishlist header: which shelf, how to group it, bulk remove/restore and export.
  let {
    shelfState = $bindable('wish'),
    group = $bindable('genre'),
    selected,
    onchange,
    onreset,
    onbulk,
    onexport,
  }: {
    shelfState: string;
    group: string;
    selected: number;
    onchange: () => void;
    onreset: () => void;
    onbulk: () => void;
    onexport: (csv: boolean) => void;
  } = $props();
</script>

<div class="controls dsc">
  <label>
    Show<select
      bind:value={shelfState}
      onchange={() => {
        onreset();
        onchange();
      }}
    >
      <option value="wish">Wishlist</option><option value="rejected">Hidden · Less like this</option>
    </select>
  </label><label>
    Group<select bind:value={group} {onchange}>
      <option value="genre">Genre</option><option value="folder">Source folder / scope</option>
    </select>
  </label><button disabled={!selected} onclick={onbulk}>
    {shelfState === 'rejected' ? 'Restore' : 'Remove'} selected ({selected})
  </button><button onclick={() => onexport(false)}> Export text </button><button onclick={() => onexport(true)}>
    Export CSV
  </button>
</div>

<style>
  .controls {
    display: flex;
    flex-wrap: wrap;
    align-items: end;
    gap: 14px;
    margin: 14px 0;
  }
</style>
