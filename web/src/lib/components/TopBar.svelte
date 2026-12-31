<script lang="ts">
    import { bytesHuman } from '../format';
    import { theme, type ThemeChoice } from '../state/theme.svelte';
    import type { View, Workspace } from '../state/workspace.svelte';
    import Icon from './Icon.svelte';
    import Logo from './Logo.svelte';
    import Menu from './Menu.svelte';
    import Segmented from './Segmented.svelte';

    let { ws }: { ws: Workspace } = $props();

    const counts = $derived(ws.diagnosticCounts);
    const result = $derived(ws.result);

    const THEMES: { value: ThemeChoice; label: string; icon: 'system' | 'sun' | 'moon' }[] = [
        { value: 'system', label: 'Match system theme', icon: 'system' },
        { value: 'light', label: 'Light theme', icon: 'sun' },
        { value: 'dark', label: 'Dark theme', icon: 'moon' },
    ];
    let themeButtons: HTMLButtonElement[] = $state([]);

    function themeKey(event: KeyboardEvent, i: number) {
        const d = event.key === 'ArrowRight' ? 1 : event.key === 'ArrowLeft' ? -1 : 0;
        if (!d) return;
        event.preventDefault();
        const next = (i + d + THEMES.length) % THEMES.length;
        const t = THEMES[next];
        if (t) theme.set(t.value);
        themeButtons[next]?.focus();
    }
</script>

<header class="top">
    <div class="brand">
        <Logo size={20} />
        <span class="name">RVASM</span>
    </div>

    <Segmented
        label="View"
        value={ws.view}
        options={[
            { value: 'assemble' as View, label: 'Assemble' },
            { value: 'simulate' as View, label: 'Simulate' },
        ]}
        onchange={(v) => (ws.view = v)}
    />

    <div class="job">
        <label class="target">
            <span class="visually-hidden">Target ISA</span>
            <select class="mono" value={ws.target} onchange={(e) => ws.setTarget(e.currentTarget.value)} data-testid="target">
                {#each ws.targets as t (t.id)}
                    <option value={t.id}>{t.label}</option>
                {/each}
            </select>
            <Icon name="chevron" size={14} />
        </label>
        <span class="status" aria-live="polite" data-testid="status">
            {#if !result}
                assembling
            {:else if counts.error > 0}
                <span class="bad">{counts.error} {counts.error === 1 ? 'error' : 'errors'}</span>
            {:else}
                <span class="ok">assembled</span>
            {/if}
            {#if result && counts.warning > 0}<span class="warn">{counts.warning} {counts.warning === 1 ? 'warning' : 'warnings'}</span>{/if}
            {#if result}
                <span class="mono dim full">{result.stats.instructions} instr</span>
                <span class="mono dim full">{bytesHuman(result.stats.textBytes)} text</span>
                {#if result.stats.dataBytes > 0}<span class="mono dim full">{bytesHuman(result.stats.dataBytes)} data</span>{/if}
                <span class="mono dim compact" title="instructions · text + data bytes"
                    >{result.stats.instructions} instr · {result.stats.textBytes}+{result.stats.dataBytes} B</span
                >
            {/if}
        </span>
    </div>

    <div class="right">
        <Menu
            id="examples-menu"
            label="Load an example program"
            align="end"
            empty="No example programs found in fixtures/programs."
            items={ws.examples.map((e) => ({ id: e.id, label: e.name, detail: e.target ?? undefined }))}
            onselect={(id) => {
                const ex = ws.examples.find((e) => e.id === id);
                if (ex) ws.loadExample(ex);
            }}
        >
            {#snippet trigger()}<Icon name="book" size={15} /> Examples <Icon name="chevron" size={13} />{/snippet}
        </Menu>
        <div class="theme" role="radiogroup" aria-label="Theme">
            {#each THEMES as t, i (t.value)}
                <button
                    bind:this={themeButtons[i]}
                    type="button"
                    role="radio"
                    aria-checked={theme.choice === t.value}
                    aria-label={t.label}
                    title={t.label}
                    tabindex={theme.choice === t.value ? 0 : -1}
                    onclick={() => theme.set(t.value)}
                    onkeydown={(e) => themeKey(e, i)}
                >
                    <Icon name={t.icon} size={15} />
                </button>
            {/each}
        </div>
    </div>
</header>

<style>
    .top {
        display: flex;
        align-items: center;
        gap: var(--s-5);
        height: 46px;
        padding: 0 var(--s-4);
        border-bottom: 1px solid var(--rule-strong);
        background: var(--paper-2);
    }
    .brand {
        display: flex;
        align-items: center;
        gap: var(--s-3);
        color: var(--ink);
    }
    .name {
        font-family: var(--font-mono);
        font-weight: 600;
        font-size: var(--t-lg);
        letter-spacing: -0.01em;
    }
    .job {
        display: flex;
        align-items: center;
        gap: var(--s-4);
        min-width: 0;
        padding-left: var(--s-5);
        border-left: 1px solid var(--rule);
        height: 28px;
    }
    .target {
        position: relative;
        display: inline-flex;
        align-items: center;
    }
    .target select {
        appearance: none;
        height: 28px;
        padding: 0 28px 0 var(--s-3);
        border: 1px solid var(--rule-strong);
        border-radius: var(--radius);
        background: var(--paper);
        font-weight: 600;
        cursor: pointer;
    }
    .target select:hover {
        border-color: var(--ink-3);
    }
    .target :global(.icon) {
        position: absolute;
        right: 8px;
        pointer-events: none;
        color: var(--ink-3);
    }
    .status {
        display: flex;
        gap: var(--s-4);
        align-items: baseline;
        white-space: nowrap;
        overflow: hidden;
        color: var(--ink-2);
    }
    .ok {
        color: var(--ink-2);
    }
    .bad {
        color: var(--error);
        font-weight: 600;
    }
    .warn {
        color: var(--warn-ink);
        font-weight: 600;
    }
    .dim {
        color: var(--ink-3);
        font-size: var(--t-sm);
    }
    .right {
        margin-left: auto;
        display: flex;
        align-items: center;
        gap: var(--s-3);
    }
    .theme {
        display: inline-flex;
        gap: 1px;
        padding: 1px;
        border: 1px solid var(--rule-strong);
        border-radius: var(--radius);
    }
    .theme button {
        display: grid;
        place-items: center;
        width: 26px;
        height: 24px;
        border: 0;
        border-radius: 3px;
        background: none;
        color: var(--ink-3);
        cursor: pointer;
    }
    .theme button:hover {
        color: var(--ink);
    }
    .theme button[aria-checked='true'] {
        background: var(--ink);
        color: var(--paper);
    }
    .compact {
        display: none;
    }
    @media (max-width: 1180px) {
        .full {
            display: none;
        }
        .compact {
            display: inline;
        }
    }
</style>
