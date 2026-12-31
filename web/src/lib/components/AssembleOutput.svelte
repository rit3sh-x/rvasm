<script lang="ts">
    import type { AssembleResult } from '../engine';
    import { download, toBinary, toHex, toListing } from '../exports';
    import { assemblyStats } from '../stats';
    import type { Workspace } from '../state/workspace.svelte';
    import Icon from './Icon.svelte';
    import ListingPanel from './ListingPanel.svelte';
    import MemoryPanel from './MemoryPanel.svelte';
    import StatList from './StatList.svelte';
    import SymbolsPanel from './SymbolsPanel.svelte';
    import Tabs from './Tabs.svelte';

    interface Props {
        ws: Workspace;
        onjump: (line: number) => void;
    }
    let { ws, onjump }: Props = $props();

    type OutTab = 'listing' | 'memory' | 'symbols' | 'stats';
    let tab = $state<OutTab>('listing');
    const result = $derived(ws.result);
    const canExport = $derived(!!result?.ok && result.listing.length > 0);
    const elfHint = $derived(
        `Static Linux executable, .text at 0x10000 (the listing starts at 0). ` +
            `chmod +x, then run it on RISC-V Linux or with qemu-riscv${ws.targetInfo?.xlen ?? 32} ./program.elf. ` +
            `Only the write and exit syscalls work.`,
    );
    let elfFailure = $state<{ result: AssembleResult; message: string } | null>(null);

    function exportElf() {
        if (!result) return;
        const built = ws.buildElf();
        if (built.ok)
            download({
                name: 'program.elf',
                mime: 'application/octet-stream',
                data: built.bytes,
            });
        else elfFailure = { result, message: built.message };
    }
</script>

<Tabs
    label="Assembler output"
    idPrefix="out"
    active={tab}
    onchange={(t) => (tab = t)}
    tabs={[
        {
            id: 'listing',
            label: 'Listing',
            count: result?.listing.filter((l) => l.kind !== 'padding').length,
        },
        { id: 'memory', label: 'Memory' },
        { id: 'symbols', label: 'Symbols', count: result?.symbols.length },
        { id: 'stats', label: 'Stats' },
    ]}
>
    {#snippet actions()}
        <span class="exp-label">Export</span>
        {#each [{ label: '.bin', title: 'Raw .text image', run: () => result && download(toBinary(result)) }, { label: '.hex', title: 'One instruction per line, ADDR: HEX', run: () => result && download(toHex(result)) }, { label: '.txt', title: 'Listing as plain text', run: () => result && download(toListing(result)) }, { label: '.elf', title: elfHint, run: exportElf }] as e (e.label)}
            <button type="button" class="exp mono" disabled={!canExport} title={canExport ? e.title : 'Fix errors to export'} onclick={e.run}>
                <Icon name="download" size={13} />{e.label}
            </button>
        {/each}
        {#if elfFailure?.result === result}
            <span class="exp-error" role="alert">{elfFailure?.message}</span>
        {/if}
    {/snippet}

    {#if !result}
        <p class="loading">Assembling.</p>
    {:else if tab === 'listing'}
        <ListingPanel
            listing={result.listing}
            symbols={result.symbols}
            vocabulary={ws.vocabulary}
            hoverLine={ws.hoverLine}
            onhoverline={(l) => (ws.hoverLine = l)}
            {onjump}
        />
    {:else if tab === 'memory'}
        <MemoryPanel sections={result.sections} />
    {:else if tab === 'symbols'}
        <SymbolsPanel symbols={result.symbols} />
    {:else}
        <div class="scroll">
            <StatList groups={assemblyStats(result, ws.assembleMs)} />
        </div>
    {/if}
</Tabs>

<style>
    .exp-label {
        font-size: var(--t-xs);
        color: var(--ink-3);
        margin-right: var(--s-1);
    }
    .exp {
        display: inline-flex;
        align-items: center;
        gap: 4px;
        height: 24px;
        padding: 0 var(--s-2);
        border: 1px solid var(--rule-strong);
        border-radius: var(--radius);
        background: var(--paper);
        font-size: var(--t-sm);
        cursor: pointer;
    }
    .exp:hover:not(:disabled) {
        background: var(--band-strong);
    }
    .exp:disabled {
        color: var(--ink-3);
        cursor: not-allowed;
        opacity: 0.6;
    }
    .exp-error {
        font-size: var(--t-xs);
        color: var(--error);
    }
    .scroll {
        position: absolute;
        inset: 0;
        overflow: auto;
    }
    .loading {
        padding: var(--s-5);
        color: var(--ink-3);
    }
</style>
