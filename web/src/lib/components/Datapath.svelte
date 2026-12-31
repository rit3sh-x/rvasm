<script lang="ts">
    import type { SimSnapshot, StageName, StageSlot } from '../engine';
    import { hex } from '../format';
    import { STAGES } from '../timeline';
    import { wireShape, type Point } from '../wire';

    interface Props {
        snapshot: SimSnapshot | null;
        lineOf: (pc: number) => number | null;
        hoverLine: number | null;
        onhoverline: (line: number | null) => void;
        onjump: (line: number) => void;
    }
    let { snapshot, lineOf, hoverLine, onhoverline, onjump }: Props = $props();

    const STAGE_TITLE: Record<StageName, string> = {
        IF: 'Fetch',
        ID: 'Decode',
        EX: 'Execute',
        MEM: 'Memory',
        WB: 'Write back',
    };

    type SlotState = 'bubble' | 'run' | 'stall' | 'flush';
    function slotState(slot: StageSlot | undefined): SlotState {
        if (!slot || slot.bubble || slot.pc === null) return 'bubble';
        if (slot.flushed) return 'flush';
        if (slot.stalled) return 'stall';
        return 'run';
    }

    const slots = $derived(STAGES.map((stage) => snapshot?.pipeline.find((s) => s.stage === stage)));
    const states = $derived(slots.map(slotState));
    const st = $derived(Object.fromEntries(STAGES.map((s, i) => [s, states[i] ?? 'bubble'])) as Record<StageName, SlotState>);

    type ForwardKey = 'exex' | 'memex' | 'memmem';
    function forwardKey(from: StageName, to: StageName): ForwardKey | null {
        if (to === 'EX') return from === 'EX' ? 'exex' : from === 'MEM' || from === 'WB' ? 'memex' : null;
        if (to === 'MEM' && (from === 'MEM' || from === 'WB')) return 'memmem';
        return null;
    }
    const forwards = $derived.by(() => {
        const out: Partial<Record<ForwardKey, string[]>> = {};
        for (const f of snapshot?.forwards ?? []) {
            const key = forwardKey(f.from, f.to);
            if (key) (out[key] ??= []).push(f.register);
        }
        return out;
    });
    const stalling = $derived(states.includes('stall'));
    const redirecting = $derived(snapshot?.events.some((e) => e.includes('redirected to')) ?? false);
    const lines = $derived(slots.map((slot) => (slot?.pc != null ? lineOf(slot.pc) : null)));

    const COL = 152;
    const BASE_WIDTH = COL * STAGES.length;
    const HEIGHT = 286;
    const BAR_TOP = 48;
    const BAR_BOTTOM = 226;

    let paneWidth = $state(0);
    const stretch = $derived(Math.max(1, paneWidth / BASE_WIDTH) ** 0.6);
    const x = $derived((stage: number, dx: number) => (stage * COL + dx) * stretch);

    type Tone = SlotState | 'path' | 'hold' | 'active';
    const PAINT_ORDER: readonly Tone[] = ['path', 'bubble', 'flush', 'run', 'stall', 'hold', 'active'];

    interface Wire {
        id: string;
        tone: Tone;
        points: [stage: number, dx: number, y: number][];
        arrow?: boolean;
        tap?: boolean;
    }

    const wires = $derived.by(() => {
        const ctl = (on: boolean, tone: Tone): Tone => (on ? tone : 'path');
        const exex = ctl(!!forwards.exex, 'active');
        const memex = ctl(!!forwards.memex, 'active');
        const memmem = ctl(!!forwards.memmem, 'active');
        const all: Wire[] = [
            {
                id: 'next-pc',
                tone: st.IF,
                points: [
                    [0, 35, 128],
                    [0, 45, 128],
                ],
                arrow: false,
            },
            {
                id: 'pc',
                tone: st.IF,
                points: [
                    [0, 67, 128],
                    [0, 86, 128],
                ],
            },
            {
                id: 'pc+4',
                tone: st.IF,
                points: [
                    [0, 76, 128],
                    [0, 76, 67],
                    [0, 86, 67],
                ],
                tap: true,
            },
            {
                id: 'pc+4-mux',
                tone: st.IF,
                points: [
                    [0, 100, 56],
                    [0, 100, 42],
                    [0, 15, 42],
                    [0, 15, 119],
                    [0, 24, 119],
                ],
            },
            {
                id: 'fetched',
                tone: st.IF,
                points: [
                    [0, 134, 128],
                    [0, 147, 128],
                ],
            },

            {
                id: 'inst',
                tone: st.ID,
                points: [
                    [1, 5, 128],
                    [1, 44, 128],
                ],
            },
            {
                id: 'inst-hazard',
                tone: st.ID,
                points: [
                    [1, 16, 128],
                    [1, 16, 67],
                    [1, 44, 67],
                ],
                tap: true,
            },
            {
                id: 'inst-imm',
                tone: st.ID,
                points: [
                    [1, 16, 128],
                    [1, 16, 206],
                    [1, 44, 206],
                ],
                tap: true,
            },
            {
                id: 'rs1',
                tone: st.ID,
                points: [
                    [1, 116, 104],
                    [1, 147, 104],
                ],
            },
            {
                id: 'rs2',
                tone: st.ID,
                points: [
                    [1, 116, 148],
                    [1, 147, 148],
                ],
            },
            {
                id: 'imm',
                tone: st.ID,
                points: [
                    [1, 116, 206],
                    [1, 147, 206],
                ],
            },

            {
                id: 'rs1-ex',
                tone: st.EX,
                points: [
                    [2, 5, 104],
                    [2, 38, 104],
                ],
            },
            {
                id: 'rs2-ex',
                tone: st.EX,
                points: [
                    [2, 5, 148],
                    [2, 38, 148],
                ],
            },
            {
                id: 'imm-ex',
                tone: st.EX,
                points: [
                    [2, 5, 206],
                    [2, 64, 206],
                    [2, 64, 173],
                    [2, 72, 173],
                ],
            },
            {
                id: 'alu-a',
                tone: st.EX,
                points: [
                    [2, 49, 113],
                    [2, 96, 113],
                ],
            },
            {
                id: 'rs2-src',
                tone: st.EX,
                points: [
                    [2, 49, 157],
                    [2, 72, 157],
                ],
            },
            {
                id: 'alu-b',
                tone: st.EX,
                points: [
                    [2, 83, 165],
                    [2, 96, 165],
                ],
            },
            {
                id: 'store-ex',
                tone: st.EX,
                points: [
                    [2, 56, 157],
                    [2, 56, 190],
                    [2, 147, 190],
                ],
                tap: true,
            },
            {
                id: 'alu-branch',
                tone: st.EX,
                points: [
                    [2, 109, 112],
                    [2, 109, 78],
                ],
            },
            {
                id: 'alu-out',
                tone: st.EX,
                points: [
                    [2, 134, 139],
                    [2, 147, 139],
                ],
            },

            {
                id: 'addr',
                tone: st.MEM,
                points: [
                    [3, 5, 139],
                    [3, 58, 139],
                ],
            },
            {
                id: 'alu-mem',
                tone: st.MEM,
                points: [
                    [3, 25, 139],
                    [3, 25, 106],
                    [3, 147, 106],
                ],
                tap: true,
            },
            {
                id: 'store-mem',
                tone: st.MEM,
                points: [
                    [3, 5, 190],
                    [3, 36, 190],
                ],
            },
            {
                id: 'store-data',
                tone: st.MEM,
                points: [
                    [3, 47, 194],
                    [3, 58, 194],
                ],
            },
            {
                id: 'load',
                tone: st.MEM,
                points: [
                    [3, 118, 158],
                    [3, 147, 158],
                ],
            },

            {
                id: 'alu-wb',
                tone: st.WB,
                points: [
                    [4, 5, 106],
                    [4, 60, 106],
                ],
            },
            {
                id: 'load-wb',
                tone: st.WB,
                points: [
                    [4, 5, 158],
                    [4, 60, 158],
                ],
            },
            {
                id: 'write-back',
                tone: st.WB,
                points: [
                    [4, 72, 132],
                    [4, 108, 132],
                    [4, 108, 274],
                    [1, 28, 274],
                    [1, 28, 150],
                    [1, 44, 150],
                ],
            },

            {
                id: 'stall',
                tone: ctl(stalling, 'hold'),
                points: [
                    [1, 80, 56],
                    [1, 80, 24],
                    [0, 56, 24],
                    [0, 56, 106],
                ],
            },
            {
                id: 'redirect',
                tone: ctl(redirecting, 'active'),
                points: [
                    [2, 109, 56],
                    [2, 109, 10],
                    [0, 7, 10],
                    [0, 7, 137],
                    [0, 24, 137],
                ],
            },

            {
                id: 'exex-a',
                tone: exex,
                points: [
                    [3, 15, 139],
                    [3, 15, 240],
                    [2, 25, 240],
                    [2, 25, 122],
                    [2, 38, 122],
                ],
                tap: true,
            },
            {
                id: 'exex-b',
                tone: exex,
                points: [
                    [2, 25, 166],
                    [2, 38, 166],
                ],
                tap: true,
            },
            {
                id: 'memex-a',
                tone: memex,
                points: [
                    [4, 108, 257],
                    [2, 15, 257],
                    [2, 15, 113],
                    [2, 38, 113],
                ],
                tap: true,
            },
            {
                id: 'memex-b',
                tone: memex,
                points: [
                    [2, 15, 157],
                    [2, 38, 157],
                ],
                tap: true,
            },
            {
                id: 'memmem',
                tone: memmem,
                points: [
                    [4, 20, 158],
                    [4, 20, 240],
                    [3, 25, 240],
                    [3, 25, 199],
                    [3, 36, 199],
                ],
                tap: true,
            },
        ];
        if (forwards.exex)
            all.push({
                id: 'exex-src',
                tone: 'active',
                points: [
                    [3, 5, 139],
                    [3, 15, 139],
                ],
                arrow: false,
            });
        if (forwards.memex)
            all.push({
                id: 'memex-src',
                tone: 'active',
                points: [
                    [4, 72, 132],
                    [4, 108, 132],
                    [4, 108, 257],
                ],
                arrow: false,
            });
        if (forwards.memmem)
            all.push({
                id: 'memmem-src',
                tone: 'active',
                points: [
                    [4, 5, 158],
                    [4, 20, 158],
                ],
                arrow: false,
            });
        return all
            .sort((a, b) => PAINT_ORDER.indexOf(a.tone) - PAINT_ORDER.indexOf(b.tone))
            .map(({ points, arrow = true, ...wire }) => {
                const pts = points.map(([stage, dx, y]): Point => [x(stage, dx), y]);
                return { ...wire, start: pts[0]!, shape: wireShape(pts, arrow) };
            });
    });

    const names = (registers: string[]) => [...new Set(registers)].join(' ');
    const routes = $derived([
        { id: 'redirect', x: x(1, 96), y: 10, label: 'branch redirect', tag: redirecting ? 'branch redirect' : null, tone: 'active' },
        { id: 'stall', x: x(0, 104), y: 24, label: 'stall', tag: stalling ? 'stall' : null, tone: 'hold' },
        { id: 'exex', x: x(2, 96), y: 240, label: 'forward EX to EX', tag: forwards.exex ? `forward ${names(forwards.exex)}` : null, tone: 'active' },
        { id: 'memmem', x: x(3, 98), y: 240, label: 'forward MEM to MEM', tag: forwards.memmem ? `forward ${names(forwards.memmem)}` : null, tone: 'active' },
        { id: 'memex', x: x(2, 96), y: 257, label: 'forward MEM to EX', tag: forwards.memex ? `forward ${names(forwards.memex)}` : null, tone: 'active' },
        { id: 'write-back', x: x(1, 96), y: 274, label: 'write back', tag: null, tone: st.WB },
    ]);
    const tagWidth = (text: string) => text.length * 6.6 + 12;
</script>

<figure class="datapath" aria-label="Five-stage pipeline datapath" bind:clientWidth={paneWidth}>
    <div class="heads">
        {#each STAGES as stage, i (stage)}
            {@const slot = slots[i]}
            {@const state = states[i] ?? 'bubble'}
            {@const line = lines[i] ?? null}
            <button
                type="button"
                class="head s-{state}"
                class:linked={line !== null && line === hoverLine}
                disabled={line === null}
                onmouseenter={() => onhoverline(line)}
                onmouseleave={() => onhoverline(null)}
                onfocus={() => onhoverline(line)}
                onblur={() => onhoverline(null)}
                onclick={() => line !== null && onjump(line)}
                aria-label="{stage} {STAGE_TITLE[stage]}: {state === 'bubble' ? 'bubble' : `${slot?.disasm ?? ''}, ${state}`}"
            >
                <span class="name"><b>{stage}</b> {STAGE_TITLE[stage]}</span>
                <span class="dis mono">{state === 'bubble' ? 'bubble' : slot?.disasm}</span>
                <span class="meta mono">
                    {#if state !== 'bubble' && slot?.pc != null}{hex(slot.pc).slice(2)}{/if}
                    {#if state === 'stall'}<span class="tag stall">stall</span>{/if}
                    {#if state === 'flush'}<span class="tag flush">flushed</span>{/if}
                </span>
            </button>
        {/each}
    </div>

    <svg viewBox="0 0 {BASE_WIDTH * stretch} {HEIGHT}" role="img" aria-label="Datapath wiring with active forwarding and branch paths highlighted">
        <defs>
            <pattern id="dp-hatch" width="6" height="6" patternUnits="userSpaceOnUse" patternTransform="rotate(45)">
                <path d="M0 0V6" class="hatch" />
            </pattern>
        </defs>

        {#snippet box(stage: StageName, dx: number, y: number, w: number, h: number, label: string[], mark = '')}
            {@const i = STAGES.indexOf(stage)}
            <g class="unit t-{st[stage]} {mark}">
                <rect x={x(i, dx)} {y} width={w * stretch} height={h} rx="3" class="box" />
                {#each label as text, k (k)}
                    <text x={x(i, dx + w / 2)} y={y + h / 2 + (k - (label.length - 1) / 2) * 15} class="lbl">{text}</text>
                {/each}
            </g>
        {/snippet}

        {#snippet mux(stage: StageName, dx: number, y: number, h: number)}
            {@const i = STAGES.indexOf(stage)}
            <g class="unit t-{st[stage]}">
                <path d="M{x(i, dx)} {y}L{x(i, dx + 11)} {y + 7}V{y + h - 7}L{x(i, dx)} {y + h}z" class="box" />
            </g>
        {/snippet}

        {#each STAGES as stage, i (stage)}
            {#if states[i] === 'flush'}
                <rect x={x(i, 0)} y="0" width={x(1, 0)} height={BAR_BOTTOM} fill="url(#dp-hatch)" />
            {/if}
        {/each}

        {#each wires as { id, tone, tap, start, shape } (id)}
            <g class="wire t-{tone}">
                <path d={shape.casing} class="casing" />
                <path d={shape.line} class="line" />
                {#if shape.tip}<path d={shape.tip} class="solid" />{/if}
                {#if tap}<circle cx={start[0]} cy={start[1]} r="2.4" class="solid" />{/if}
            </g>
        {/each}

        {#each [1, 2, 3, 4] as i (i)}
            {@const mark = i === 1 && stalling ? 'held' : (i === 1 && st.IF === 'flush') || (i === 2 && st.ID === 'flush') ? 'flushed' : ''}
            <g class="bar t-{states[i]} {mark}">
                <rect x={x(i, 0) - 5} y={BAR_TOP} width="10" height={BAR_BOTTOM - BAR_TOP} rx="2" />
                <text x={x(i, 0)} y={BAR_TOP - 10}>{STAGES[i - 1]}/{STAGES[i]}</text>
            </g>
        {/each}

        {@render mux('IF', 24, 108, 40)}
        {@render box('IF', 45, 106, 22, 44, ['PC'], stalling ? 'held' : '')}
        {@render box('IF', 86, 90, 48, 76, ['Instr', 'mem'])}
        {@render box('IF', 86, 56, 28, 22, ['+4'])}

        {@render box('ID', 44, 56, 72, 22, ['Hazard'], stalling ? 'held' : '')}
        {@render box('ID', 44, 90, 72, 76, ['Reg', 'file'])}
        {@render box('ID', 44, 195, 72, 22, ['Imm'])}

        {@render mux('EX', 38, 95, 36)}
        {@render mux('EX', 38, 139, 36)}
        {@render mux('EX', 72, 148, 34)}
        <g class="unit t-{st.EX}">
            <path d="M{x(2, 96)} 97L{x(2, 134)} 119V159L{x(2, 96)} 181V149L{x(2, 103)} 139L{x(2, 96)} 129z" class="box" />
            <text x={x(2, 118.5)} y="139" class="lbl">ALU</text>
        </g>
        {@render box('EX', 82, 56, 54, 22, ['Branch'], redirecting ? 'taken' : '')}

        {@render mux('MEM', 36, 180, 28)}
        {@render box('MEM', 58, 122, 60, 86, ['Data', 'mem'])}

        {@render mux('WB', 60, 94, 76)}

        {#each routes as route (route.id)}
            <g class="route t-{route.tone}">
                {#if route.tag}
                    <rect x={route.x - tagWidth(route.tag) / 2} y={route.y - 7.5} width={tagWidth(route.tag)} height="15" rx="2" />
                    <text x={route.x} y={route.y} class="tag-text">{route.tag}</text>
                {:else}
                    <text x={route.x} y={route.y} class="name-text">{route.label}</text>
                {/if}
            </g>
        {/each}

        {#each STAGES as stage, i (stage)}
            {@const linked = lines[i] != null && lines[i] === hoverLine}
            {#if linked || states[i] === 'stall'}
                <rect x={x(i, 0)} y="0" width={x(1, 0)} height={BAR_BOTTOM} class="wash" class:linked />
            {/if}
        {/each}
    </svg>
</figure>

<style>
    .datapath {
        margin: 0;
        display: flex;
        flex-direction: column;
        min-width: 0;
    }
    .heads {
        display: grid;
        grid-template-columns: repeat(5, minmax(0, 1fr));
        border-bottom: 1px solid var(--rule);
    }
    .head {
        display: flex;
        flex-direction: column;
        align-items: flex-start;
        gap: 1px;
        min-width: 0;
        padding: var(--s-2) var(--s-3) var(--s-3);
        border: 0;
        border-left: 1px solid var(--rule);
        background: none;
        text-align: left;
        cursor: pointer;
    }
    .head:first-child {
        border-left: 0;
    }
    .head:disabled {
        cursor: default;
    }
    .head:not(:disabled):hover,
    .head.linked {
        background: var(--link-wash);
    }
    .head.linked .dis {
        color: var(--accent-ink);
    }
    .head:focus-visible {
        outline-offset: -2px;
    }
    .name {
        font-size: var(--t-xs);
        color: var(--ink-3);
        white-space: nowrap;
    }
    .name b {
        color: var(--ink);
        font-weight: 600;
        margin-right: 2px;
    }
    .dis {
        font-size: var(--t-code);
        color: var(--ink);
        width: 100%;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
    }
    .meta {
        display: flex;
        gap: var(--s-2);
        align-items: center;
        min-height: 16px;
        font-size: var(--t-xs);
        color: var(--ink-3);
    }
    .s-bubble .dis {
        color: var(--ink-3);
    }
    .s-flush .dis {
        text-decoration: line-through;
        text-decoration-thickness: 1.5px;
        color: var(--ink-2);
    }
    .tag {
        font-family: var(--font-ui);
        padding: 0 5px;
        line-height: 15px;
        border-radius: 2px;
    }
    .tag.stall {
        background: var(--warn-wash);
        color: var(--warn-ink);
    }
    .tag.flush {
        background: var(--accent-wash);
        color: var(--accent-ink);
    }

    svg {
        width: 100%;
        height: auto;
        display: block;
        font-family: var(--font-ui);
    }
    .hatch {
        stroke: var(--rule);
        stroke-width: 2;
    }
    .wash {
        fill: var(--warn-wash);
        opacity: 0.5;
        pointer-events: none;
    }
    .wash.linked {
        fill: var(--link-wash);
        opacity: 1;
    }

    .wire {
        color: var(--rule-strong);
        transition: color var(--dur) var(--ease-out);
    }
    .wire.t-run,
    .wire.t-stall {
        color: var(--ink-2);
    }
    .wire.t-flush {
        color: var(--ink-3);
    }
    .line,
    .casing {
        fill: none;
        stroke: currentColor;
        stroke-width: 1.25;
    }
    .casing {
        stroke: var(--paper);
        stroke-width: 5;
    }
    .solid {
        fill: currentColor;
    }
    .t-path .line {
        stroke-dasharray: 3 3;
    }
    .wire.t-active {
        color: var(--accent);
    }
    .wire.t-hold {
        color: var(--warn);
    }
    .t-active .line,
    .t-hold .line {
        stroke-width: 2;
    }

    .box {
        fill: var(--paper);
        stroke: var(--rule-strong);
        stroke-width: 1.25;
        stroke-linejoin: round;
        transition:
            fill var(--dur) var(--ease-out),
            stroke var(--dur) var(--ease-out);
    }
    .lbl {
        font-size: 13px;
        text-anchor: middle;
        dominant-baseline: central;
        fill: var(--ink-3);
    }
    .unit.t-run .box,
    .unit.t-stall .box {
        fill: var(--paper-raised);
        stroke: var(--ink);
    }
    .unit.t-run .lbl,
    .unit.t-stall .lbl {
        fill: var(--ink);
        font-weight: 500;
    }
    .unit.t-flush .box {
        stroke: var(--ink-3);
    }
    .unit.held .box {
        fill: color-mix(in oklab, var(--warn) 16%, var(--paper));
        stroke: var(--warn);
    }
    .unit.taken .box {
        fill: color-mix(in oklab, var(--accent) 12%, var(--paper));
        stroke: var(--accent);
    }

    .bar rect {
        fill: var(--paper-2);
        stroke: var(--rule-strong);
        stroke-width: 1.25;
        transition:
            fill var(--dur) var(--ease-out),
            stroke var(--dur) var(--ease-out);
    }
    .bar.t-run rect,
    .bar.t-stall rect {
        stroke: var(--ink-2);
    }
    .bar.held rect {
        fill: color-mix(in oklab, var(--warn) 30%, var(--paper));
        stroke: var(--warn);
    }
    .bar.flushed rect {
        fill: color-mix(in oklab, var(--accent) 16%, var(--paper));
        stroke: var(--accent);
    }
    .bar text {
        font-family: var(--font-mono);
        font-size: 11px;
        text-anchor: middle;
        dominant-baseline: central;
        fill: var(--ink-3);
    }

    .route text {
        text-anchor: middle;
        dominant-baseline: central;
    }
    .name-text {
        font-size: 11.5px;
        fill: var(--ink-3);
        paint-order: stroke;
        stroke: var(--paper);
        stroke-width: 8;
        stroke-linejoin: round;
    }
    .tag-text {
        font-family: var(--font-mono);
        font-size: 11px;
        font-weight: 600;
    }
    .route.t-active rect {
        fill: var(--accent);
    }
    .route.t-active .tag-text {
        fill: var(--on-accent);
    }
    .route.t-hold rect {
        fill: color-mix(in oklab, var(--warn) 24%, var(--paper));
        stroke: var(--warn);
    }
    .route.t-hold .tag-text {
        fill: var(--warn-ink);
    }
</style>
