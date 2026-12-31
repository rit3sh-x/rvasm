<script lang="ts">
    import type { SymbolInfo } from '../engine';
    import { parseHex } from '../format';
    import Icon from './Icon.svelte';

    interface Props {
        symbols: SymbolInfo[];
    }
    let { symbols }: Props = $props();

    type Key = 'name' | 'value' | 'section' | 'binding';
    let sortKey = $state<Key>('value');
    let ascending = $state(true);
    let query = $state('');

    const COMPARE: Record<Key, (a: SymbolInfo, b: SymbolInfo) => number> = {
        name: (a, b) => a.name.localeCompare(b.name),
        value: (a, b) => {
            const d = parseHex(a.value) - parseHex(b.value);
            return d < 0n ? -1 : d > 0n ? 1 : 0;
        },
        section: (a, b) => (a.section ?? '~').localeCompare(b.section ?? '~'),
        binding: (a, b) => a.binding.localeCompare(b.binding),
    };

    const rows = $derived.by(() => {
        const q = query.trim().toLowerCase();
        const filtered = q === '' ? symbols : symbols.filter((s) => s.name.toLowerCase().includes(q) || s.value.includes(q));
        const cmp = COMPARE[sortKey];
        return filtered.toSorted((a, b) => (ascending ? 1 : -1) * (cmp(a, b) || a.name.localeCompare(b.name)));
    });

    function sortBy(key: Key) {
        if (sortKey === key) ascending = !ascending;
        else {
            sortKey = key;
            ascending = true;
        }
    }

    const COLUMNS: { key: Key; label: string }[] = [
        { key: 'name', label: 'Name' },
        { key: 'value', label: 'Value' },
        { key: 'section', label: 'Section' },
        { key: 'binding', label: 'Binding' },
    ];
</script>

<div class="wrap">
    <div class="toolbar">
        <label class="search">
            <Icon name="search" size={14} />
            <span class="visually-hidden">Filter symbols</span>
            <input type="search" placeholder="Filter by name or value" bind:value={query} />
        </label>
        <span class="mono total">{rows.length} of {symbols.length}</span>
    </div>
    {#if symbols.length === 0}
        <div class="empty">
            <p>No symbols.</p>
            <p class="sub">Labels such as <code>main:</code> and constants from <code>.equ</code> are listed here.</p>
        </div>
    {:else}
        <div class="scroll">
            <table class="mono">
                <thead>
                    <tr>
                        {#each COLUMNS as col (col.key)}
                            <th scope="col" aria-sort={sortKey === col.key ? (ascending ? 'ascending' : 'descending') : 'none'}>
                                <button type="button" onclick={() => sortBy(col.key)}>
                                    {col.label}
                                    {#if sortKey === col.key}<span class="arrow" class:up={ascending}><Icon name="chevron" size={12} /></span>{/if}
                                </button>
                            </th>
                        {/each}
                    </tr>
                </thead>
                <tbody class="greenbar">
                    {#each rows as s (s.name)}
                        <tr>
                            <td class="name">{s.name}</td>
                            <td>{s.value}</td>
                            <td class="sec">{s.section ?? 'absolute'}</td>
                            <td class="badges">
                                <span class="badge b-{s.binding}">{s.binding}</span>
                                {#if s.visibility === 'hidden'}<span class="badge b-hidden">hidden</span>{/if}
                                {#if s.kind === 'constant'}<span class="badge b-const">const</span>{/if}
                            </td>
                        </tr>
                    {:else}
                        <tr><td colspan="4" class="none">No symbol matches “{query}”.</td></tr>
                    {/each}
                </tbody>
            </table>
        </div>
    {/if}
</div>

<style>
    .wrap {
        position: absolute;
        inset: 0;
        display: flex;
        flex-direction: column;
    }
    .toolbar {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: var(--s-4);
        padding: var(--s-3) var(--s-4);
        border-bottom: 1px solid var(--rule);
    }
    .search {
        display: flex;
        align-items: center;
        gap: var(--s-2);
        color: var(--ink-3);
        border: 1px solid var(--rule-strong);
        border-radius: var(--radius);
        padding: 0 var(--s-3);
        height: 28px;
        width: min(280px, 100%);
        background: var(--paper);
    }
    .search:focus-within {
        border-color: var(--accent);
        box-shadow: 0 0 0 1px var(--accent);
    }
    input {
        border: 0;
        background: none;
        outline: none;
        width: 100%;
        color: var(--ink);
    }
    input::placeholder {
        color: var(--ink-3);
    }
    .total {
        color: var(--ink-3);
        font-size: var(--t-sm);
    }
    .scroll {
        flex: 1;
        overflow: auto;
    }
    table {
        width: 100%;
        border-collapse: collapse;
        font-size: var(--t-code);
        line-height: var(--row);
    }
    th {
        position: sticky;
        top: 0;
        background: var(--paper);
        border-bottom: 1px solid var(--rule);
        text-align: left;
        padding: 0;
    }
    th button {
        width: 100%;
        display: flex;
        gap: 4px;
        border: 0;
        background: none;
        text-align: left;
        padding: var(--s-2) var(--s-4);
        font-family: var(--font-ui);
        font-size: var(--t-xs);
        font-weight: 600;
        color: var(--ink-3);
        cursor: pointer;
    }
    th button:hover {
        color: var(--ink);
    }
    .arrow {
        color: var(--ink);
        align-self: center;
    }
    .arrow.up {
        transform: rotate(180deg);
    }
    td {
        padding: 0 var(--s-4);
        white-space: nowrap;
    }
    .name {
        font-weight: 600;
    }
    .sec {
        color: var(--ink-2);
    }
    .badges {
        display: flex;
        gap: var(--s-2);
        align-items: center;
        height: var(--row);
    }
    .badge {
        font-family: var(--font-ui);
        font-size: var(--t-xs);
        line-height: 16px;
        padding: 0 6px;
        border-radius: 2px;
        border: 1px solid var(--rule-strong);
        color: var(--ink-2);
    }
    .b-global {
        background: var(--ink);
        border-color: var(--ink);
        color: var(--paper);
    }
    .b-weak {
        border-style: dashed;
    }
    .b-hidden {
        color: var(--ink-3);
    }
    .b-const {
        color: var(--syn-number);
        border-color: currentColor;
    }
    .none {
        color: var(--ink-3);
        padding: var(--s-4);
        font-family: var(--font-ui);
    }
    .empty {
        padding: var(--s-6);
        color: var(--ink-2);
    }
    .empty p {
        margin: 0;
    }
    .empty .sub {
        color: var(--ink-3);
        margin-top: var(--s-2);
    }
    code {
        font-family: var(--font-mono);
    }
</style>
