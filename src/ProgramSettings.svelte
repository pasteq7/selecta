<script lang="ts">
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { programsChanged } from './lib/programChanges';
  import { message, type Root } from './lib/types';
  import { rootCaption, type Program, type TransferStatus } from './lib/transfers';
  let { roots, onchanged = () => {} }: { roots: Root[]; onchanged?: () => void } = $props();
  let defaultProgram = $state(localStorage.getItem('selecta.defaultProgram') ?? '');
  let programs = $state<Program[]>([]),
    form = $state(false),
    editing = $state<number | null>(null),
    label = $state(''),
    commandLine = $state(''),
    directory = $state<{ id: number; label: string } | null>(null),
    existingDir = $state(''),
    useRoot = $state(false),
    defaultRoot = $state(''),
    autoOpen = $state(true),
    pending = $state(false),
    error = $state(''),
    notice = $state('');
  async function action<T>(kind: string, data: object = {}): Promise<T> {
    return invoke('transfer_action', { action: { kind, ...data } });
  }
  async function refresh() {
    try {
      programs = (await invoke<TransferStatus>('transfer_status')).programs;
    } catch (e) {
      error = message(e);
    }
  }
  function edit(p: Program | null) {
    editing = p?.id ?? null;
    label = p?.label ?? '';
    commandLine = p?.commandLine ?? '';
    existingDir = p?.workingDirectory ?? '';
    directory = null;
    useRoot = p ? !p.workingDirectory : false;
    defaultRoot = p?.rootId?.toString() ?? '';
    autoOpen = p?.autoOpen ?? true;
    error = '';
    notice = '';
    form = true;
  }
  async function choose(kind: 'directory' | 'executable') {
    pending = true;
    error = '';
    try {
      const value = await action<{ id: number; label: string } | null>('chooseProgram', { choiceKind: kind });
      if (value) {
        if (kind === 'directory') directory = value;
        else commandLine = '"' + value.label.replaceAll('"', '') + '" {url}';
      }
    } catch (e) {
      error = message(e);
    } finally {
      pending = false;
    }
  }
  async function check() {
    pending = true;
    error = '';
    notice = '';
    try {
      notice = (await action<{ detail: string }>('checkCommand', { commandLine })).detail;
    } catch (e) {
      error = message(e);
    } finally {
      pending = false;
    }
  }
  async function save() {
    pending = true;
    error = '';
    notice = '';
    try {
      await action('saveCommand', {
        draft: {
          id: editing,
          label,
          commandLine,
          directoryChoice: directory?.id ?? null,
          selectedRoot: useRoot,
          rootId: defaultRoot ? Number(defaultRoot) : null,
          autoOpen,
        },
      });
      form = false;
      await refresh();
      onchanged();
      programsChanged();
      notice = 'Program saved.';
    } catch (e) {
      error = message(e);
    } finally {
      pending = false;
    }
  }
  async function remove(id: number) {
    pending = true;
    try {
      await action('deleteProgram', { id });
      await refresh();
      onchanged();
      programsChanged();
    } catch (e) {
      error = message(e);
    } finally {
      pending = false;
    }
  }
  onMount(() => {
    void refresh();
  });
</script>

<section class="program-settings" aria-label="External program settings">
  <header>
    <div>
      <h2>External programs</h2>
      <p>Send a release to your tools, then review their new output here.</p>
    </div>
    <button class="primary" onclick={() => edit(null)}>Add program</button>
  </header>
  {#if error}<p class="feedback error" role="alert">{error}</p>{/if}{#if notice}<p class="feedback" role="status">
      {notice}
    </p>{/if}
  {#if form}<form
      class="program-editor"
      onsubmit={(e) => {
        e.preventDefault();
        void save();
      }}
    >
      <h3>{editing ? 'Edit program' : 'New program'}</h3>
      <label>
        Name<input aria-label="Program name" maxlength="128" bind:value={label} placeholder="Album tool" required />
      </label>
      <label>
        Command line
        <div class="input-action">
          <input
            aria-label="Program command line"
            maxlength="16384"
            bind:value={commandLine}
            placeholder={'"C:\\Tools\\album-tool.exe" {url}'}
            required
          /><button type="button" disabled={pending} onclick={() => choose('executable')}>Browse…</button>
        </div>
      </label>
      <p class="hint">
        Quote paths with spaces. <code>{'{url}'}</code> inserts the release link as a literal argument.
      </p>
      <label>
        Working / output folder
        <div class="input-action">
          <span>
            {useRoot
              ? 'Selected music root'
              : directory?.label || existingDir || 'Choose where the program creates its files'}
          </span><button type="button" disabled={pending || useRoot} onclick={() => choose('directory')}>
            Choose folder…
          </button>
        </div>
      </label>
      <label class="check"><input type="checkbox" bind:checked={autoOpen} /> Prepare import review automatically</label>
      <p class="hint">
        Switch to Review while you monitor the run. Otherwise show Ready to import without leaving your music.
      </p>
      <details>
        <summary>Advanced</summary><label class="check">
          <input type="checkbox" bind:checked={useRoot} /> Use a music root as the working folder
        </label>{#if useRoot}<label>
            Default working root<select aria-label="Default working root" bind:value={defaultRoot}>
              <option value="">Ask when ambiguous</option>{#each roots as r}<option value={String(r.id)}>
                  {rootCaption(r)}
                </option>{/each}
            </select>
          </label>{/if}
        <p class="hint">Runs execute directly without a shell. Pipelines and interactive input are not supported.</p>
      </details>
      <div class="actions">
        <button type="button" disabled={pending || !commandLine.trim()} onclick={check}>
          Check configuration
        </button><button
          type="submit"
          class="primary"
          disabled={pending || !label.trim() || !commandLine.trim() || (!useRoot && !directory && !existingDir)}
        >
          Save program
        </button><button type="button" onclick={() => (form = false)}>Cancel</button>
      </div>
    </form>{/if}
  {#each programs as p (p.id)}<article class="program">
      <div>
        <strong>{p.label}</strong><small>{p.workingDirectory || 'Selected music root'}</small><small>
          {p.autoOpen ? 'Automatic import review' : 'Manual import review'}
        </small>
      </div>
      <button
        aria-pressed={String(p.id) === (defaultProgram || String(programs[0]?.id))}
        onclick={() => {
          defaultProgram = String(p.id);
          localStorage.setItem('selecta.defaultProgram', defaultProgram);
          programsChanged();
        }}
      >
        {String(p.id) === (defaultProgram || String(programs[0]?.id)) ? 'Default' : 'Use as default'}
      </button><button disabled={pending} onclick={() => edit(p)}>Edit program</button><button
        disabled={pending}
        onclick={() => remove(p.id)}
      >
        Remove configuration
      </button>
    </article>{/each}
  {#if !programs.length && !form}<p class="empty">
      Add your first program. Its terminal and generated files will stay connected to the release you send.
    </p>{/if}
</section>

<style>
  .program-settings {
    min-width: 0;
    max-width: 1000px;
  }
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
  }
  h2 {
    font-size: 20px;
    font-weight: 500;
    margin: 0 0 8px;
  }
  h3 {
    margin: 0;
    font-size: 16px;
  }
  p {
    font-size: 12px;
    line-height: 1.65;
    color: var(--muted);
  }
  .program-editor {
    display: grid;
    gap: 16px;
    background: var(--panel);
    padding: 20px;
    border: 1px solid var(--line);
    border-radius: 8px;
    margin: 18px 0;
  }
  .program-editor label {
    display: grid;
    gap: 7px;
    font-size: 12px;
    color: var(--muted);
  }
  input:not([type='checkbox']),
  select {
    width: 100%;
    font-size: 12px;
  }
  .input-action {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  .input-action > span {
    flex: 1;
    overflow-wrap: anywhere;
  }
  .input-action > input {
    flex: 1;
    min-width: 0;
  }
  .check {
    display: flex !important;
    align-items: center;
  }
  .hint {
    font-size: 11px;
    margin: 0;
  }
  button {
    font-size: 12px;
    white-space: normal;
  }
  button:not(.primary) {
    background: var(--field);
    border: 1px solid var(--line);
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  details {
    font-size: 12px;
  }
  details label {
    margin-top: 12px;
  }
  .program {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 16px 0;
    border-bottom: 1px solid var(--line);
  }
  .program > div {
    flex: 1;
    min-width: 0;
  }
  .program strong {
    font-size: 13px;
  }
  .program small {
    display: block;
    font-size: 11px;
    color: var(--muted);
    overflow-wrap: anywhere;
    margin-top: 6px;
  }
  .feedback {
    padding: 12px;
    border: 1px solid var(--line);
    font-size: 12px;
  }
  .error {
    color: var(--error);
  }
  .empty {
    padding: 24px 0;
  }
  @media (max-width: 650px) {
    .program {
      flex-wrap: wrap;
    }
    .program > div {
      flex-basis: 100%;
    }
    .input-action {
      flex-wrap: wrap;
    }
    .input-action > input {
      flex-basis: 100%;
    }
    header {
      flex-wrap: wrap;
    }
  }
</style>
