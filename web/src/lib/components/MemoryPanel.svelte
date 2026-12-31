<script lang="ts">
    import type { SectionInfo } from '../engine';
    import { bytesHuman, hex, hexByte } from '../format';
    import { hexDump } from '../hexdump';

    interface Props {
        sections: SectionInfo[];
    }
    let { sections }: Props = $props();

    let filter = $state<string | null>(null);
    const ordered = $derived(sections.toSorted((a, b) => a.address - b.address));
    const total = $derived(ordered.reduce((n, s) => n + s.size, 0));
    const visible = $derived(filter === null ? ordered : ordered.filter((s) => s.name === filter));

    function share(size: number): number {
        return total === 0 ? 0 : Math.max(size / total, 0.07);
    }

    const KIND_LABEL: Record<SectionInfo['kind'], string> = {
        text: 'code',
        data: 'data',
        bss: 'zero-fill',
        tdata: 'TLS data',
        tbss: 'TLS zero-fill',
        other: 'other',
    };

    function toggle(name: string) {
        filter = filter === name ? null : name;
    }
</script>

{#if ordered.length === 0}
    <div class="empty">
        <p>No sections yet.</p>
        <p class="sub">Code goes in <code>.text</code> at 0x00000000; <code>.data</code> starts at 0x10000000.</p>
    </div>
{:else}
    <div class="scroll">
        <section class="map" aria-label="Section map">
            <div class="strip" role="group" aria-label="Sections, width proportional to size">
                {#each ordered as s, i (s.name)}
                    {#if i > 0 && (ordered[i - 1]?.address ?? 0) + (ordered[i - 1]?.size ?? 0) < s.address}
                        <span
                            class="gap"
                            title="Unmapped: {hex((ordered[i - 1]?.address ?? 0) + (ordered[i - 1]?.size ?? 0))} to {hex(s.address)}"
                            aria-hidden="true"
                        ></span>
                    {/if}
                    <button
                        type="button"
                        class="seg kind-{s.kind}"
                        class:active={filter === s.name}
                        class:dim={filter !== null && filter !== s.name}
                        style:flex-grow={share(s.size)}
                        aria-pressed={filter === s.name}
                        onclick={() => toggle(s.name)}
                    >
                        <span class="seg-name mono">{s.name}</span>
                        <span class="seg-size mono">{hex(s.address)} · {bytesHuman(s.size)}</span>
                    </button>
                {/each}
            </div>
            <table class="legend mono">
                <thead>
                    <tr>
                        <th scope="col">Section</th>
                        <th scope="col">Kind</th>
                        <th scope="col" class="num">Start</th>
                        <th scope="col" class="num">End</th>
                        <th scope="col" class="num">Size</th>
                    </tr>
                </thead>
                <tbody>
                    {#each ordered as s (s.name)}
                        <tr class:active={filter === s.name}>
                            <td>{s.name}</td>
                            <td class="kind">{KIND_LABEL[s.kind]}</td>
                            <td class="num">{hex(s.address)}</td>
                            <td class="num">{hex(s.address + Math.max(s.size, 1) - 1)}</td>
                            <td class="num">{s.size}</td>
                        </tr>
                    {/each}
                </tbody>
            </table>
        </section>

        <section class="dump" aria-label="Hex dump">
            <header>
                <h3>Bytes</h3>
                <div class="filters" role="group" aria-label="Filter hex dump by section">
                    <button type="button" aria-pressed={filter === null} onclick={() => (filter = null)}>All</button>
                    {#each ordered as s (s.name)}
                        <button type="button" aria-pressed={filter === s.name} onclick={() => toggle(s.name)}>{s.name}</button>
                    {/each}
                </div>
            </header>
            {#each visible as s (s.name)}
                <div class="dump-section">
                    <div class="dump-head mono">{s.name} <span>{hex(s.address)}</span></div>
                    {#if s.bytes.length === 0}
                        <p class="nobits">{s.size} bytes, zero-filled at load. No bytes are stored in the image.</p>
                    {:else}
                        <div class="rows mono greenbar">
                            {#each hexDump(s.bytes, s.address) as row (row.address)}
                                <div class="row">
                                    <span class="a">{hex(row.address).slice(2)}</span>
                                    <span class="b">
                                        {#each row.cells as cell, c (c)}<span class="cell" class:gap4={c % 4 === 0 && c > 0} class:none={cell === null}
                                                >{cell === null ? '  ' : hexByte(cell)}</span
                                            >{/each}
                                    </span>
                                    <span class="t">{row.ascii}</span>
                                </div>
                            {/each}
                        </div>
                    {/if}
                </div>
            {/each}
        </section>
    </div>
{/if}

<style>
    .scroll {
        position: absolute;
        inset: 0;
        overflow: auto;
        padding: var(--s-4) var(--s-4) var(--s-6);
    }
    .strip {
        display: flex;
        align-items: stretch;
        gap: 2px;
        height: 52px;
    }
    .seg {
        flex-basis: 0;
        min-width: 0;
        display: flex;
        flex-direction: column;
        justify-content: space-between;
        padding: 6px 8px;
        border: 1px solid var(--rule-strong);
        border-radius: 2px;
        background: var(--paper-2);
        text-align: left;
        cursor: pointer;
        overflow: hidden;
        transition:
            opacity var(--dur) var(--ease-out),
            background-color var(--dur) var(--ease-out);
    }
    .seg:hover {
        background: var(--band-strong);
    }
    .seg.kind-text {
        background: var(--band-strong);
    }
    .seg.kind-bss,
    .seg.kind-tbss {
        background: repeating-linear-gradient(135deg, transparent 0 5px, var(--rule) 5px 6px), var(--paper);
    }
    .seg.active {
        border-color: var(--ink);
        box-shadow: inset 0 0 0 1px var(--ink);
    }
    .seg.dim {
        opacity: 0.45;
    }
    .seg-name {
        font-weight: 600;
        white-space: nowrap;
        overflow: hidden;
        text-overflow: ellipsis;
    }
    .seg-size {
        font-size: var(--t-xs);
        color: var(--ink-2);
        white-space: nowrap;
    }
    .gap {
        flex: 0 0 18px;
        background: repeating-linear-gradient(90deg, var(--rule-strong) 0 2px, transparent 2px 5px);
        background-size: 100% 1px;
        background-repeat: no-repeat;
        background-position: center;
    }
    .legend {
        width: auto;
        min-width: 60%;
        margin-top: var(--s-4);
        border-collapse: collapse;
        font-size: var(--t-sm);
    }
    .legend th {
        font-family: var(--font-ui);
        font-size: var(--t-xs);
        font-weight: 600;
        color: var(--ink-3);
        text-align: left;
        padding: 2px var(--s-3) 4px 0;
        border-bottom: 1px solid var(--rule);
    }
    .legend th.num {
        text-align: right;
    }
    .legend th,
    .legend td {
        padding-right: var(--s-6);
    }
    .legend td {
        padding-top: 2px;
        padding-bottom: 2px;
        line-height: var(--row);
    }
    .legend tr.active td {
        background: var(--band);
    }
    .legend .kind {
        color: var(--ink-3);
        font-family: var(--font-ui);
    }
    .num {
        text-align: right;
    }
    .dump {
        margin-top: var(--s-6);
    }
    .dump header {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: var(--s-4);
        padding-bottom: var(--s-3);
        border-bottom: 1px dashed var(--rule-strong);
    }
    h3 {
        margin: 0;
        font-size: var(--t-sm);
        font-weight: 600;
        color: var(--ink-2);
    }
    .filters {
        display: flex;
        flex-wrap: wrap;
        gap: var(--s-1);
    }
    .filters button {
        border: 1px solid transparent;
        background: none;
        border-radius: 3px;
        padding: 1px var(--s-3);
        font-family: var(--font-mono);
        font-size: var(--t-sm);
        color: var(--ink-3);
        cursor: pointer;
    }
    .filters button:hover {
        color: var(--ink);
    }
    .filters button[aria-pressed='true'] {
        color: var(--ink);
        border-color: var(--rule-strong);
        background: var(--paper-2);
    }
    .dump-head {
        margin: var(--s-4) 0 var(--s-2);
        font-weight: 600;
    }
    .dump-head span {
        color: var(--ink-3);
        font-weight: 400;
        margin-left: var(--s-3);
    }
    .rows {
        font-size: var(--t-code);
        line-height: var(--row);
    }
    .row {
        display: grid;
        grid-template-columns: 10ch max-content 1fr;
        gap: var(--s-5);
        padding: 0 var(--s-2);
    }
    .a {
        color: var(--ink-3);
    }
    .cell {
        margin-left: 1ch;
        white-space: pre;
    }
    .cell:first-child {
        margin-left: 0;
    }
    .cell.gap4 {
        margin-left: 2ch;
    }
    .t {
        color: var(--ink-2);
        white-space: pre;
    }
    .nobits {
        margin: 0;
        color: var(--ink-3);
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
