<script lang="ts">
    import type { Diagnostic } from '../engine';
    import Icon from './Icon.svelte';

    interface Props {
        diagnostics: Diagnostic[];
        title?: string;
        onjump: (line: number, column: number) => void;
    }
    let { diagnostics, title = 'Problems', onjump }: Props = $props();

    const ICON = { error: 'error', warning: 'warning', note: 'note' } as const;
    const sorted = $derived(diagnostics.toSorted((a, b) => a.range.line - b.range.line || a.range.column - b.range.column));
</script>

<section class="problems" aria-label={title}>
    <header>
        <h2>{title}</h2>
        <span class="mono count">{diagnostics.length}</span>
    </header>
    {#if sorted.length === 0}
        <p class="clean"><Icon name="check" size={14} /> No problems. Every line assembled.</p>
    {:else}
        <ul>
            {#each sorted as d, i (i)}
                <li>
                    <button type="button" class="row {d.severity}" onclick={() => onjump(d.range.line, d.range.column)}>
                        <span class="sev" aria-label={d.severity}><Icon name={ICON[d.severity]} size={14} /></span>
                        <span class="loc mono">{d.range.line}:{d.range.column}</span>
                        <span class="msg">
                            {d.message}
                            {#if d.help}<span class="help">{d.help}</span>{/if}
                        </span>
                    </button>
                </li>
            {/each}
        </ul>
    {/if}
</section>

<style>
    .problems {
        display: flex;
        flex-direction: column;
        min-height: 0;
        max-height: 100%;
        border-top: 1px dashed var(--rule-strong);
        background: var(--paper);
    }
    header {
        display: flex;
        align-items: baseline;
        gap: var(--s-3);
        padding: var(--s-3) var(--s-4) var(--s-2);
    }
    h2 {
        margin: 0;
        font-size: var(--t-sm);
        font-weight: 600;
        color: var(--ink-2);
    }
    .count {
        font-size: var(--t-xs);
        color: var(--ink-3);
    }
    ul {
        list-style: none;
        margin: 0;
        padding: 0 0 var(--s-2);
        overflow: auto;
    }
    .row {
        display: grid;
        grid-template-columns: 16px 6ch 1fr;
        align-items: baseline;
        gap: var(--s-3);
        width: 100%;
        padding: 3px var(--s-4);
        border: 0;
        background: none;
        text-align: left;
        cursor: pointer;
        color: var(--ink);
    }
    .row:hover {
        background: var(--band);
    }
    .row:focus-visible {
        outline-offset: -2px;
    }
    .sev {
        align-self: center;
    }
    .error .sev {
        color: var(--error);
    }
    .warning .sev {
        color: var(--warn-ink);
    }
    .note .sev {
        color: var(--note);
    }
    .loc {
        color: var(--ink-3);
        font-size: var(--t-sm);
    }
    .help {
        display: block;
        color: var(--ink-2);
        font-size: var(--t-sm);
    }
    .clean {
        display: flex;
        align-items: center;
        gap: var(--s-3);
        margin: 0;
        padding: 0 var(--s-4) var(--s-3);
        color: var(--ink-3);
    }
</style>
