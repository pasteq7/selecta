<script lang="ts">
  import './discovery-shared.css';

  // Previous / next page of the Wishlist.
  let {
    total,
    offset,
    pageSize,
    onpage,
  }: { total: number; offset: number; pageSize: number; onpage: (offset: number) => void } = $props();
</script>

<div class="controls dsc">
  <span>{total} records total</span><button disabled={!offset} onclick={() => onpage(offset - pageSize)}>
    Previous {pageSize}
  </button><button disabled={offset + pageSize >= total} onclick={() => onpage(offset + pageSize)}>
    Next {pageSize}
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
  .controls > span {
    font-size: 12px;
    align-self: center;
    margin-right: auto;
  }
</style>
