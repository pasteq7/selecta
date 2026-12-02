<script lang="ts">
  import { discoveryAction as act } from './lib/discovery';
  import './settings-form.css';

  let { onnotice, onerror }: { onnotice: (text: string) => void; onerror: (e: unknown) => void } = $props();

  type Pair = { discovery: string; memory: string };
  let defaults = $state<Pair>({ discovery: '', memory: '' });
  let discovery = $state('');
  let memory = $state('');
  let saved = $state<Pair>({ discovery: '', memory: '' });
  let saving = $state(false);
  const dirty = $derived(discovery.trim() !== saved.discovery || memory.trim() !== saved.memory);

  async function load() {
    try {
      const r = await act<{ own: Pair; defaults: Pair }>('promptInstructions');
      defaults = r.defaults;
      // Show the text in use: the user's own, or the built-in default to start editing from.
      discovery = r.own.discovery || r.defaults.discovery;
      memory = r.own.memory || r.defaults.memory;
      saved = {
        discovery: discovery.trim(),
        memory: memory.trim(),
      };
    } catch (e) {
      onerror(e);
    }
  }
  $effect(() => {
    void load();
  });

  async function save() {
    saving = true;
    try {
      // Text equal to the default is stored as empty, so later default improvements still apply.
      const own = (text: string, base: string) => (text.trim() === base.trim() ? '' : text.trim());
      await act('savePromptInstructions', {
        instructions: { discovery: own(discovery, defaults.discovery), memory: own(memory, defaults.memory) },
      });
      saved = { discovery: discovery.trim(), memory: memory.trim() };
      onnotice('Prompt instructions saved. They apply to the next request.');
    } catch (e) {
      onerror(e);
    } finally {
      saving = false;
    }
  }
</script>

<section class="settings-card prompts">
  <h2>AI prompt</h2>
  <p>
    The instructions sent before your library context. The answer format is still enforced, so edits change what is
    picked, not how it is returned. Reset restores the built-in text.
  </p>
  <label>
    Discover<textarea aria-label="Discover instructions" rows="8" bind:value={discovery}></textarea>
  </label>
  <div class="controls">
    <button disabled={discovery.trim() === defaults.discovery.trim()} onclick={() => (discovery = defaults.discovery)}>
      Reset Discover
    </button>
  </div>
  <label>
    Memory<textarea aria-label="Memory instructions" rows="6" bind:value={memory}></textarea>
  </label>
  <div class="controls">
    <button disabled={memory.trim() === defaults.memory.trim()} onclick={() => (memory = defaults.memory)}>
      Reset Memory
    </button><button disabled={!dirty || saving} onclick={save}>{saving ? 'Saving…' : 'Save prompt'}</button>
  </div>
</section>

<style>
  .prompts textarea {
    background: var(--field);
    color: var(--ink);
    border: 1px solid var(--line);
    border-radius: 6px;
    padding: 8px 9px;
    font: inherit;
    font-size: 12px;
    line-height: 1.5;
    resize: vertical;
    width: 100%;
    max-width: 760px;
    box-sizing: border-box;
  }
</style>
