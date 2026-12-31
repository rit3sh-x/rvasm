<script lang="ts">
    import { branchTargets, pcRelativeMnemonics } from '../branch-target';
    import type { ListingLine, SymbolInfo, Vocabulary } from '../engine';
    import { hex } from '../format';

    interface Props {
        listing: ListingLine[];
        symbols: SymbolInfo[];
        vocabulary: Vocabulary;
        hoverLine: number | null;
        onhoverline: (line: number | null) => void;
        onjump: (line: number) => void;
    }
    let { listing, symbols, vocabulary, hoverLine, onhoverline, onjump }: Props = $props();

    const pcRelative = $derived(pcRelativeMnemonics(vocabulary));
    const targets = $derived(branchTargets(listing, symbols, pcRelative));

    type Row = ListingLine & { target: string | undefined; repeat: number; band: boolean; groupStart: boolean; groupEnd: boolean; grouped: boolean };
    interface Group {
        section: string;
        rows: Row[];
    }

    function dataRows(hexBytes: string): string[] {
        const bytes = hexBytes.split(' ').filter((b) => b !== '...');
        const rows: string[] = [];
        for (let i = 0; i < bytes.length; i += 8) {
            const row = bytes.slice(i, i + 8);
            rows.push([row.slice(0, 4).join(''), row.slice(4).join('')].join(' ').trim());
        }
        if (hexBytes.endsWith('...') && rows.length > 0) rows[rows.length - 1] += '…';
        return rows.length > 0 ? rows : [''];
    }

    const groups = $derived.by(() => {
        const out: Group[] = [];
        listing.forEach((line, i) => {
            let group = out.at(-1);
            if (!group || group.section !== line.section) {
                group = { section: line.section, rows: [] };
                out.push(group);
            }
            const prev = listing[i - 1];
            const next = listing[i + 1];
            const last = group.rows.at(-1);
            if (line.kind === 'padding' && last?.kind === 'padding' && last.line === line.line && last.hex === line.hex && last.disasm === line.disasm) {
                last.repeat++;
                last.size += line.size;
                return;
            }
            const samePrev = !!prev && prev.pseudo && line.pseudo && prev.line === line.line && prev.section === line.section;
            const sameNext = !!next && next.pseudo && line.pseudo && next.line === line.line && next.section === line.section;
            const chunks = line.disasm === '' ? dataRows(line.hex) : [line.hex];
            chunks.forEach((hexChunk, k) => {
                group.rows.push({
                    ...line,
                    address: line.address + k * 8,
                    hex: hexChunk,
                    target: k === 0 ? targets.get(line) : undefined,
                    repeat: 1,
                    band: Math.floor(group.rows.length / 3) % 2 === 1,
                    grouped: samePrev || sameNext,
                    groupStart: !samePrev && k === 0,
                    groupEnd: !sameNext,
                });
            });
        });
        return out;
    });
</script>

{#if listing.length === 0}
    <div class="empty">
        <p>Nothing assembled yet.</p>
        <p class="sub">Each instruction you write appears here with its address and encoded bytes.</p>
    </div>
{:else}
    <div class="scroll" role="region" aria-label="Listing" onmouseleave={() => onhoverline(null)}>
        <table class="mono">
            <colgroup>
                <col style:width="calc(8ch + 26px)" />
                <col style:width="calc(17ch + 26px)" />
                <col style:width="calc(32ch + 16px)" />
                <col style:width="calc(4ch + 26px)" />
                <col />
            </colgroup>
            <thead>
                <tr>
                    <th scope="col" class="addr">Address</th>
                    <th scope="col" class="bytes">Bytes</th>
                    <th scope="col" class="dis">Disassembly</th>
                    <th scope="col" class="ln">Line</th>
                    <th scope="col">Source</th>
                </tr>
            </thead>
            {#each groups as group (group.section + group.rows[0]?.address)}
                <tbody>
                    <tr class="section-row">
                        <th colspan="5" scope="rowgroup">{group.section}</th>
                    </tr>
                    {#each group.rows as row (row.address + ':' + row.section)}
                        <tr
                            class:band={row.band}
                            class:linked={row.line === hoverLine}
                            class:grouped={row.grouped}
                            class:g-start={row.grouped && row.groupStart}
                            class:g-end={row.grouped && row.groupEnd}
                            onmouseenter={() => onhoverline(row.line)}
                            ondblclick={() => onjump(row.line)}
                        >
                            <td class="addr">{hex(row.address).slice(2)}</td>
                            <td class="bytes">
                                {row.hex}{#if row.disasm !== '' && row.size === 2}<abbr class="rvc" title="Compressed (16-bit RVC encoding)">C</abbr>{/if}
                            </td>
                            <td class="dis"
                                >{row.disasm}{#if row.target}<span class="target">→ {row.target}</span>{/if}{#if row.repeat > 1}<span
                                        class="target"
                                        title="{row.repeat} identical padding items, {row.size} bytes">× {row.repeat}</span
                                    >{/if}</td
                            >
                            <td class="ln">
                                <button type="button" class="ln-btn" onclick={() => onjump(row.line)} aria-label="Go to line {row.line}">{row.line}</button>
                            </td>
                            <td class="src">
                                {#if row.groupStart}{row.source}{#if row.grouped}<span class="pseudo" title="Pseudo-instruction expansion">
                                            pseudo</span
                                        >{/if}{/if}
                            </td>
                        </tr>
                    {/each}
                </tbody>
            {/each}
        </table>
    </div>
{/if}

<style>
    .scroll {
        position: absolute;
        inset: 0;
        overflow: auto;
    }
    table {
        width: 100%;
        min-width: 96ch;
        table-layout: fixed;
        border-collapse: collapse;
        font-size: var(--t-code);
        line-height: var(--row);
    }
    thead th {
        position: sticky;
        top: 0;
        z-index: 2;
        background: var(--paper);
        font-family: var(--font-ui);
        font-size: var(--t-xs);
        font-weight: 600;
        color: var(--ink-3);
        text-align: left;
        padding: var(--s-2) var(--s-3);
        border-bottom: 1px solid var(--rule);
        white-space: nowrap;
    }
    .section-row th {
        position: sticky;
        top: 29px;
        z-index: 1;
        background: var(--paper);
        text-align: left;
        padding: var(--s-3) var(--s-3) var(--s-1);
        color: var(--ink-2);
        font-weight: 600;
        border-bottom: 1px dashed var(--rule-strong);
    }
    td {
        padding: 0 var(--s-3);
        white-space: nowrap;
        vertical-align: top;
    }
    tr.band td {
        background: var(--band);
    }
    tr.linked td {
        background: var(--link-wash);
    }
    tr.linked .ln-btn {
        color: var(--accent-ink);
        font-weight: 600;
    }
    td.addr {
        color: var(--ink-3);
    }
    td.bytes {
        color: var(--ink-2);
    }
    td.dis {
        color: var(--ink);
    }
    .target {
        margin-left: 1ch;
        color: var(--ink-3);
    }
    .ln {
        text-align: right;
    }
    td.src {
        color: var(--ink-2);
        position: relative;
        padding-left: var(--s-5);
    }
    td {
        overflow: hidden;
        text-overflow: ellipsis;
    }
    tr.grouped .src::before {
        content: '';
        position: absolute;
        left: 6px;
        top: 0;
        bottom: 0;
        width: 1px;
        background: var(--ink-3);
    }
    tr.g-start .src::before {
        top: 50%;
    }
    tr.g-end .src::before {
        bottom: 50%;
    }
    tr.g-start .src::after,
    tr.g-end .src::after {
        content: '';
        position: absolute;
        left: 6px;
        top: 50%;
        width: 5px;
        height: 1px;
        background: var(--ink-3);
    }
    .pseudo {
        font-family: var(--font-ui);
        font-size: var(--t-xs);
        color: var(--ink-3);
        margin-left: var(--s-3);
    }
    .rvc {
        display: inline-block;
        margin-left: 6px;
        padding: 0 4px;
        line-height: 15px;
        font-size: var(--t-xs);
        border: 1px solid var(--rule-strong);
        border-radius: 2px;
        color: var(--ink-2);
        text-decoration: none;
        vertical-align: 1px;
    }
    .ln-btn {
        border: 0;
        background: none;
        padding: 0 2px;
        color: var(--ink-3);
        cursor: pointer;
        font: inherit;
    }
    .ln-btn:hover {
        color: var(--ink);
        text-decoration: underline;
        text-underline-offset: 3px;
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
        max-width: 48ch;
    }
</style>
