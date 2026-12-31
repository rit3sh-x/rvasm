<script lang="ts">
    import { tick } from 'svelte';
    import { hex } from '../format';
    import { STAGE_LETTER, type TimelineModel } from '../timeline';

    interface Props {
        model: TimelineModel;
        lineOf: (pc: number) => number | null;
        hoverLine: number | null;
        onhoverline: (line: number | null) => void;
        onjump: (line: number) => void;
    }
    let { model, lineOf, hoverLine, onhoverline, onjump }: Props = $props();

    const CELL = 26;
    const first = $derived(model.rows[0]?.start ?? Math.max(model.cycle, 0));
    const columns = $derived(Math.max(model.cycle - first + 1, 0));
    const cycles = $derived(Array.from({ length: columns }, (_, i) => first + i));
    const sparse = $derived(String(model.cycle).length > 3);

    let scroller: HTMLDivElement | undefined = $state();

    $effect(() => {
        void model.cycle;
        void tick().then(() => {
            if (!scroller) return;
            const max = scroller.scrollWidth - scroller.clientWidth;
            scroller.scrollLeft = Math.max(0, Math.floor(max / CELL) * CELL);
            scroller.scrollTop = scroller.scrollHeight;
        });
    });
</script>

<div class="timeline" style:--cell="{CELL}px">
    {#if model.rows.length === 0}
        <p class="empty">Step the simulator to draw the pipeline diagram: one row per instruction, one column per cycle.</p>
    {:else}
        <div class="scroll" bind:this={scroller} role="region" aria-label="Pipeline timeline" tabindex="-1">
            <div class="grid" style:--cols={columns}>
                <div class="corner">Instruction</div>
                <div class="cycles mono" aria-hidden="true">
                    {#each cycles as c (c)}
                        <span class:now={c === model.cycle}>{sparse && c % 5 !== 0 && c !== model.cycle ? '' : c}</span>
                    {/each}
                </div>

                {#each model.rows as row, i (row.id)}
                    {@const line = lineOf(row.pc)}
                    <button
                        type="button"
                        class="label mono"
                        class:band={Math.floor(i / 3) % 2 === 1}
                        class:linked={line !== null && line === hoverLine}
                        class:retired={row.done}
                        onmouseenter={() => onhoverline(line)}
                        onmouseleave={() => onhoverline(null)}
                        onclick={() => line !== null && onjump(line)}
                        title={hex(row.pc)}
                    >
                        <span class="pc">{hex(row.pc).slice(-4)}</span>
                        <span class="dis">{row.disasm}</span>
                    </button>
                    <div
                        class="track"
                        class:band={Math.floor(i / 3) % 2 === 1}
                        class:linked={line !== null && line === hoverLine}
                        role="img"
                        aria-label="{row.disasm}: {row.cells.map((c) => `${c.stage}${c.state === 'run' ? '' : ' ' + c.state}`).join(', ')}"
                    >
                        <span class="now-col" style:left="{(model.cycle - first) * CELL}px" aria-hidden="true"></span>
                        {#each row.cells as cell, k (k)}
                            <span class="cell mono st-{cell.state}" style:left="{(row.start - first + k) * CELL}px">{STAGE_LETTER[cell.stage]}</span>
                        {/each}
                    </div>
                {/each}
            </div>
        </div>
    {/if}
</div>

<style>
    .timeline {
        position: absolute;
        inset: 0;
        display: flex;
        flex-direction: column;
    }
    .scroll {
        flex: 1;
        overflow: auto;
        outline: none;
    }
    .grid {
        display: grid;
        grid-template-columns: minmax(180px, 26ch) minmax(calc((var(--cols) + 1) * var(--cell)), 1fr);
        width: max-content;
        min-width: 100%;
        font-size: var(--t-sm);
    }
    .corner,
    .cycles {
        position: sticky;
        top: 0;
        z-index: 3;
        background: var(--paper);
        border-bottom: 1px solid var(--rule);
        height: 24px;
    }
    .corner {
        left: 0;
        z-index: 4;
        display: flex;
        align-items: center;
        padding: 0 var(--s-3);
        font-size: var(--t-xs);
        font-weight: 600;
        color: var(--ink-3);
        border-right: 1px solid var(--rule);
    }
    .cycles {
        display: flex;
        align-items: center;
        font-size: var(--t-xs);
        color: var(--ink-3);
    }
    .cycles span {
        width: var(--cell);
        flex: none;
        text-align: center;
    }
    .cycles span.now {
        color: var(--accent-ink);
        font-weight: 600;
    }
    .label {
        position: sticky;
        left: 0;
        z-index: 2;
        display: flex;
        gap: var(--s-3);
        align-items: center;
        min-width: 0;
        height: var(--row);
        padding: 0 var(--s-3);
        border: 0;
        border-right: 1px solid var(--rule);
        background: var(--paper);
        text-align: left;
        color: var(--ink);
        font-size: var(--t-sm);
        cursor: pointer;
    }
    .label.retired {
        color: var(--ink-2);
    }
    .label:focus-visible {
        outline-offset: -2px;
    }
    .pc {
        color: var(--ink-3);
        flex: none;
    }
    .dis {
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
    }
    .band {
        background: var(--band);
    }
    .label.band {
        background: color-mix(in oklch, var(--band) 100%, var(--paper));
    }
    .linked,
    .label.linked {
        background: color-mix(in oklch, var(--accent) 9%, var(--paper));
    }
    .track {
        position: relative;
        height: var(--row);
    }
    .now-col {
        position: absolute;
        top: 0;
        bottom: 0;
        width: var(--cell);
        background: var(--accent-wash);
    }
    .cell {
        position: absolute;
        top: 2px;
        width: calc(var(--cell) - 2px);
        height: calc(var(--row) - 4px);
        margin-left: 1px;
        display: grid;
        place-items: center;
        border-radius: 2px;
        font-size: var(--t-sm);
        font-weight: 600;
        color: var(--ink);
        background: var(--paper-2);
        box-shadow: inset 0 0 0 1px var(--rule-strong);
    }
    .st-stall {
        background: var(--warn-wash);
        box-shadow: inset 0 0 0 1px var(--warn);
        color: var(--warn-ink);
    }
    .st-flush {
        color: var(--ink-3);
        background: repeating-linear-gradient(135deg, transparent 0 3px, var(--rule) 3px 4px), var(--paper);
        text-decoration: line-through;
        box-shadow: inset 0 0 0 1px var(--rule-strong);
    }
    .empty {
        margin: 0;
        padding: var(--s-5);
        color: var(--ink-3);
        max-width: 56ch;
    }
</style>
