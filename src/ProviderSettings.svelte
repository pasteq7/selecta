<script lang="ts">
  import {
    discoveryAction as act,
    isLocal,
    PROVIDERS,
    type DiscoveryJob,
    type Provider,
    type ProviderConfig,
  } from './lib/discovery';
  import './settings-form.css';

  let {
    provider = $bindable(),
    model = $bindable(),
    ollamaUrl = $bindable(),
    key = $bindable(),
    dirty = $bindable(),
    configs,
    jobs,
    onprovider,
    onsaved,
    refresh,
    onnotice,
    onerror,
  }: {
    provider: Provider;
    model: string;
    ollamaUrl: string;
    /** The API key being typed; never read back from the native side. */
    key: string;
    /** True while the fields differ from what is saved. */
    dirty: boolean;
    configs: ProviderConfig[];
    jobs: DiscoveryJob[];
    /** The provider drop-down changed: reload that provider's saved model and URL. */
    onprovider: () => void;
    /** The configuration was saved. */
    onsaved: () => void;
    /** Re-reads provider status from the native side. */
    refresh: () => Promise<void>;
    onnotice: (text: string) => void;
    onerror: (e: unknown) => void;
  } = $props();

  let checkId = $state<number | null>(null);
  const checkJob = $derived(checkId === null ? undefined : jobs.find((j) => j.id === checkId));
  const checking = $derived(
    (!!checkJob && ['running', 'retrying'].includes(checkJob.state)) || (checkId !== null && !checkJob)
  );
  const checkText = $derived.by(() => {
    const j = checkJob;
    if (!j) return '';
    if (j.state === 'success') {
      const m = j.detail
        .replace(/^.*?:\s*/, '')
        .split(', ')
        .filter(Boolean);
      const n = m.length;
      const has = m.includes(model) || m.includes(`models/${model}`);
      return `Connected · ${n >= 50 ? '50+' : n} models${model && n && !has && n < 50 ? ` · "${model}" not listed` : ''} · ${Math.round(j.elapsedMs)} ms`;
    }
    if (j.state === 'failed') return j.error || 'Connection failed';
    if (j.state === 'cancelled') return 'Check cancelled';
    return 'Checking…';
  });
  const local = $derived(isLocal(provider));
  const saved = $derived(configs.find((c) => c.config.provider === provider)?.credentialPresent);

  async function save() {
    try {
      await act('saveConfig', { config: { provider, model, ollamaUrl }, key: key || null });
      key = '';
      dirty = false;
      onnotice('Provider configuration saved. No generation requested.');
      await refresh();
      onsaved();
    } catch (e) {
      onerror(e);
    }
  }
  async function check() {
    try {
      checkId = await act<number>('check', { provider });
    } catch (e) {
      onerror(e);
    }
  }
  async function removeKey() {
    try {
      await act('saveConfig', { config: { provider, model, ollamaUrl }, key: '' });
      key = '';
      await refresh();
      onnotice('Saved key removed.');
    } catch (e) {
      onerror(e);
    }
  }
</script>

<section class="settings-card">
  <h2>AI providers</h2>
  <p>
    Each provider keeps its own model and encrypted key. Connection checks list models; they never generate
    recommendations.
  </p>
  <div class="controls">
    <label>
      Provider<select bind:value={provider} onchange={onprovider}>
        {#each PROVIDERS as p (p.id)}<option value={p.id}>{p.label}{'local' in p ? ' · local' : ''}</option>{/each}
      </select>
    </label><label>
      Model ID<input
        aria-label="Model ID"
        bind:value={model}
        oninput={() => (dirty = true)}
        placeholder="Your available model ID"
      />
    </label>{#if local}<label>
        Loopback origin<input bind:value={ollamaUrl} oninput={() => (dirty = true)} />
      </label>{:else}<label>
        API key · {saved ? 'saved securely' : 'not configured'}<input
          type="password"
          autocomplete="off"
          aria-label="Provider API key"
          bind:value={key}
          oninput={() => (dirty = true)}
          placeholder="Leave empty to keep saved key"
        />
      </label>{/if}
  </div>
  <div class="controls">
    <button onclick={save}>Save provider</button><button disabled={dirty || checking} onclick={check}>
      {checking ? 'Checking…' : 'Check connection'}
    </button>{#if !local}<button onclick={removeKey}>
        Remove key
      </button>{/if}{#if checkJob && checkJob.provider === provider}<span
        class="check-result"
        class:ok={checkJob.state === 'success'}
        class:bad={checkJob.state === 'failed'}
        role="status"
      >
        <i aria-hidden="true"></i>{checkText}
      </span>{/if}
  </div>
</section>
