<script lang="ts">
    import { hex, hexByte, parseAddress, parseHex } from '../format';
    import { hexDump } from '../hexdump';
    import Switch from './Switch.svelte';

    interface Props {
        cycle: number;
        sp: string | undefined;
        bookmarks: { label: string; address: number }[];
        read: (address: number, length: number) => Uint8Array;
    }
    let { cycle, sp, bookmarks, read }: Props = $props();

    const ROWS = 16;
    const WIDTH = 16;

    let followSp = $state(true);
    let input = $state('0x7ffffff0');
    let invalid = $state(false);
    let address = $state(0x7fff_fff0);

    const spValue = $derived(sp === undefined ? null : Number(parseHex(sp) & 0xffff_ffffn));
    const center = $derived(followSp && spValue !== null ? spValue : address);
    const base = $derived(Math.max(0, center - (center % WIDTH) - WIDTH * 4));

    let previous: { base: number; bytes: Uint8Array } | null = null;
    const view = $derived.by(() => {
        void cycle;
        const bytes = read(base, ROWS * WIDTH);
        const before = previous && previous.base === base ? previous.bytes : null;
        previous = { base, bytes };
        return { rows: hexDump(bytes, base, WIDTH), before };
    });

    function go(value: number) {
        followSp = false;
        address = value;
        input = hex(value);
        invalid = false;
    }

    function submit(event: SubmitEvent) {
        event.preventDefault();
        const parsed = parseAddress(input);
        invalid = parsed === null;
        if (parsed !== null) go(parsed);
    }
</script>

<div class="mem">
    <form class="bar" onsubmit={submit}>
        <label class="addr">
            <span class="visually-hidden">Address</span>
            <input class="mono" class:invalid bind:value={input} spellcheck="false" aria-invalid={invalid} aria-describedby={invalid ? 'mem-err' : undefined} />
        </label>
        <button type="submit" class="go">Go</button>
        <Switch label="Follow sp" checked={followSp} onchange={(v) => (followSp = v)} />
        <div class="marks">
            {#each bookmarks as b (b.label)}
                <button type="button" class="mark mono" onclick={() => go(b.address)}>{b.label}</button>
            {/each}
        </div>
    </form>
    {#if invalid}<p class="err" id="mem-err">Enter a hex address such as 10000000, or #decimal.</p>{/if}
    <div class="rows mono" role="table" aria-label="Memory from {hex(base)}">
        {#each view.rows as row, r (row.address)}
            <div class="row" role="row" class:band={Math.floor(r / 3) % 2 === 1}>
                <span class="a" role="rowheader">{hex(row.address).slice(2)}</span>
                <span class="b" role="cell">
                    {#each row.cells as cell, c (c)}
                        {@const i = r * WIDTH + c}
                        {@const addr = row.address + c}
                        <span
                            class="cell"
                            class:gap4={c % 4 === 0 && c > 0}
                            class:changed={view.before !== null && cell !== null && view.before[i] !== cell}
                            class:sp={spValue !== null && addr === spValue}>{cell === null ? '  ' : hexByte(cell)}</span
                        >
                    {/each}
                </span>
                <span class="t" role="cell">{row.ascii}</span>
            </div>
        {/each}
    </div>
</div>

<style>
    .mem {
        position: absolute;
        inset: 0;
        display: flex;
        flex-direction: column;
        overflow: auto;
    }
    .bar {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: var(--s-3);
        padding: var(--s-3) var(--s-4);
    }
    .addr input {
        width: 13ch;
        height: 26px;
        padding: 0 var(--s-3);
        border: 1px solid var(--rule-strong);
        border-radius: var(--radius);
        background: var(--paper);
    }
    .addr input:focus {
        outline: none;
        border-color: var(--accent);
        box-shadow: 0 0 0 1px var(--accent);
    }
    .addr input.invalid {
        border-color: var(--error);
    }
    .go,
    .mark {
        height: 26px;
        padding: 0 var(--s-3);
        border: 1px solid var(--rule-strong);
        border-radius: var(--radius);
        background: var(--paper-2);
        cursor: pointer;
    }
    .go:hover,
    .mark:hover {
        background: var(--band-strong);
    }
    .marks {
        display: flex;
        gap: var(--s-1);
        margin-left: auto;
    }
    .mark {
        border-color: transparent;
        background: none;
        color: var(--ink-2);
        font-size: var(--t-sm);
    }
    .err {
        margin: 0;
        padding: 0 var(--s-4) var(--s-2);
        color: var(--error);
        font-size: var(--t-sm);
    }
    .rows {
        font-size: var(--t-sm);
        line-height: 20px;
        padding-bottom: var(--s-3);
    }
    .row {
        display: grid;
        grid-template-columns: 9ch max-content 1fr;
        gap: var(--s-4);
        padding: 0 var(--s-4);
    }
    .row.band {
        background: var(--band);
    }
    .a {
        color: var(--ink-3);
    }
    .cell {
        margin-left: 0.6ch;
        padding: 0 1px;
        border-radius: 2px;
    }
    .cell:first-child {
        margin-left: 0;
    }
    .cell.gap4 {
        margin-left: 1.4ch;
    }
    .cell.changed {
        background: var(--accent-wash);
        color: var(--accent-ink);
        font-weight: 600;
    }
    .cell.sp {
        box-shadow: inset 0 0 0 1px var(--ink-2);
    }
    .t {
        color: var(--ink-3);
        white-space: pre;
    }
</style>
