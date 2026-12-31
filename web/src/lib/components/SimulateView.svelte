<script lang="ts">
    import type { Workspace } from '../state/workspace.svelte';
    import { PREDICTORS, SPEEDS, type Simulation, type Speed } from '../state/simulation.svelte';
    import { hex } from '../format';
    import { simulationStats } from '../stats';
    import Datapath from './Datapath.svelte';
    import Icon from './Icon.svelte';
    import MemoryViewer from './MemoryViewer.svelte';
    import Registers from './Registers.svelte';
    import Segmented from './Segmented.svelte';
    import StatList from './StatList.svelte';
    import Switch from './Switch.svelte';
    import Tabs from './Tabs.svelte';
    import Timeline from './Timeline.svelte';

    interface Props {
        ws: Workspace;
        sim: Simulation;
        lineOf: (pc: number) => number | null;
        onjump: (line: number, column?: number) => void;
    }
    let { ws, sim, lineOf, onjump }: Props = $props();

    type SideTab = 'memory' | 'console' | 'events' | 'stats';
    let sideTab = $state<SideTab>('console');

    const snap = $derived(sim.snapshot);
    const stale = $derived(sim.isStale(ws.source, ws.target));
    const canStep = $derived(sim.status === 'paused' || sim.status === 'running');

    const speedOptions = SPEEDS.map((s) => ({
        value: s,
        label: Number.isFinite(s) ? `${s}` : 'Max',
        title: Number.isFinite(s) ? `${s} cycles per second` : 'As fast as possible',
    }));

    const bookmarks = $derived.by(() => {
        const out = [{ label: 'sp', address: 0x7fff_fff0 }];
        for (const s of ws.result?.sections ?? []) out.push({ label: s.name, address: s.address });
        return out;
    });

    const statusText = $derived.by(() => {
        if (sim.status === 'unloaded') return sim.failure.length > 0 ? 'Cannot load: fix the errors below' : 'Not loaded';
        if (snap?.halted) {
            return snap.exitCode === null ? `Halted: ${snap.haltReason ?? 'stopped'}` : `Halted: exit ${snap.exitCode}`;
        }
        return sim.status === 'running' ? 'Running' : 'Paused';
    });

    $effect(() => {
        if (sim.status === 'unloaded' && (sim.failure.length === 0 || (stale && ws.result?.ok))) sim.load(ws.source, ws.target);
    });

    function reload() {
        ws.assembleNow();
        sim.load(ws.source, ws.target);
    }

    function onkeydown(event: KeyboardEvent) {
        if (event.key === 'F10') {
            event.preventDefault();
            sim.step();
        } else if (event.key === 'F5' && event.shiftKey) {
            event.preventDefault();
            sim.reset();
        } else if (event.key === 'F5') {
            event.preventDefault();
            sim.toggleRun();
        }
    }

    function exitLine(): string {
        if (!snap?.halted) return '';
        return snap.exitCode === null ? `[${snap.haltReason ?? 'halted'}]` : `[exit ${snap.exitCode}]`;
    }
</script>

<svelte:window {onkeydown} />

<div class="sim">
    <div class="toolbar" role="toolbar" aria-label="Simulator controls">
        <div class="group">
            <button type="button" class="tool" onclick={() => sim.step()} disabled={!canStep || sim.status === 'running'} title="Step one cycle (F10)">
                <Icon name="step" /> Step
            </button>
            <button
                type="button"
                class="tool primary"
                onclick={() => sim.toggleRun()}
                disabled={!canStep}
                aria-pressed={sim.status === 'running'}
                title="Run or pause (F5)"
            >
                <Icon name={sim.status === 'running' ? 'pause' : 'play'} />
                {sim.status === 'running' ? 'Pause' : 'Run'}
            </button>
            <Segmented size="sm" label="Speed in cycles per second" value={sim.speed} options={speedOptions} onchange={(v: Speed) => (sim.speed = v)} />
            <button type="button" class="tool icon-only" onclick={() => sim.runToEnd()} disabled={!canStep} title="Run to end" aria-label="Run to end">
                <Icon name="end" />
            </button>
            <button
                type="button"
                class="tool icon-only"
                onclick={() => sim.reset()}
                disabled={sim.status === 'unloaded'}
                title="Reset (Shift+F5)"
                aria-label="Reset"
            >
                <Icon name="reset" />
            </button>
        </div>
        <div class="group config">
            <Switch label="Pipeline" checked={sim.config.pipeline} onchange={(v) => sim.setConfig({ pipeline: v }, ws.source, ws.target)} />
            <Switch
                label="Forwarding"
                checked={sim.config.forwarding}
                disabled={!sim.config.pipeline}
                onchange={(v) => sim.setConfig({ forwarding: v }, ws.source, ws.target)}
            />
            <label class="select">
                <span>Predictor</span>
                <select
                    value={sim.config.branchPrediction}
                    disabled={!sim.config.pipeline}
                    onchange={(e) => {
                        const id = PREDICTORS.find((p) => p.id === e.currentTarget.value)?.id;
                        if (id) sim.setConfig({ branchPrediction: id }, ws.source, ws.target);
                    }}
                >
                    {#each PREDICTORS as p (p.id)}<option value={p.id}>{p.label}</option>{/each}
                </select>
            </label>
        </div>
        <div class="readout mono" aria-live="polite">
            <span><span class="k">cycle</span> {snap?.cycle ?? 0}</span>
            <span><span class="k">pc</span> {snap ? hex(snap.pc) : '-'}</span>
            <span class="state" class:halted={snap?.halted} class:running={sim.status === 'running'}>{statusText}</span>
        </div>
    </div>

    {#if stale && sim.status !== 'unloaded'}
        <div class="stale" role="status">
            The source changed since this run was loaded.
            <button type="button" onclick={reload}>Reload program</button>
        </div>
    {/if}

    {#if sim.failure.length > 0}
        <div class="failure" role="status">
            <p class="failure-title">The program does not assemble, so there is nothing to run.</p>
            <p>
                Fix the {sim.failure.length === 1 ? 'problem' : `${sim.failure.length} problems`} listed under the editor. The simulator reloads as soon as the source
                assembles.
            </p>
        </div>
    {:else}
        <div class="body">
            <div class="pane datapath-pane">
                <Datapath snapshot={snap} {lineOf} hoverLine={ws.hoverLine} onhoverline={(l) => (ws.hoverLine = l)} onjump={(l) => onjump(l)} />
            </div>
            <div class="pane timeline-pane">
                <div class="pane-head">
                    <h2>Pipeline timeline</h2>
                    <span class="legend">
                        <span class="k-cell">F D X M W</span> stage
                        <span class="k-cell stall">D</span> stall
                        <span class="k-cell flush">F</span> flushed
                    </span>
                </div>
                <div class="pane-body">
                    <Timeline model={sim.timeline} {lineOf} hoverLine={ws.hoverLine} onhoverline={(l) => (ws.hoverLine = l)} onjump={(l) => onjump(l)} />
                </div>
            </div>
            <div class="regs-pane">
                <Registers
                    registers={snap?.registers ?? []}
                    previous={sim.previousRegisters}
                    fregisters={snap?.fregisters ?? null}
                    vocabulary={ws.vocabulary}
                />
            </div>
            <div class="side-tabs">
                <Tabs
                    label="Simulator output"
                    idPrefix="simside"
                    active={sideTab}
                    onchange={(t) => (sideTab = t)}
                    tabs={[
                        { id: 'console', label: 'Console' },
                        { id: 'memory', label: 'Memory' },
                        { id: 'events', label: 'Events', count: sim.log.length },
                        { id: 'stats', label: 'Stats' },
                    ]}
                >
                    {#if sideTab === 'console'}
                        <pre class="console mono" aria-live="polite">{snap?.console ?? ''}{#if snap?.halted}<span class="exit"
                                >{(snap.console.endsWith('\n') || snap.console === '' ? '' : '\n') + exitLine()}</span
                            >{/if}{#if !snap?.console && !snap?.halted}<span class="placeholder"
                                >Program output appears here. Write with ecall: a7 = 1 prints a0, 4 prints a string, 11 a character.</span
                            >{/if}</pre>
                    {:else if sideTab === 'memory'}
                        <MemoryViewer cycle={snap?.cycle ?? -1} sp={snap?.registers[2]} {bookmarks} read={(a, n) => sim.readMemory(a, n)} />
                    {:else if sideTab === 'events'}
                        <ol class="events mono">
                            {#each sim.log.toReversed() as e, i (sim.log.length - i)}
                                <li class:now={e.cycle === snap?.cycle}><span class="c">{e.cycle}</span><span>{e.text}</span></li>
                            {:else}
                                <li class="placeholder">Stalls, forwards, flushes and syscalls are logged here as they happen.</li>
                            {/each}
                        </ol>
                    {:else if snap}
                        <div class="stats-scroll"><StatList groups={simulationStats(snap.stats)} /></div>
                    {/if}
                </Tabs>
            </div>
        </div>
    {/if}
</div>

<style>
    .sim {
        display: flex;
        flex-direction: column;
        height: 100%;
        min-height: 0;
        min-width: 0;
    }
    .toolbar {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: var(--s-3) var(--s-5);
        padding: var(--s-2) var(--s-4);
        border-bottom: 1px solid var(--rule);
        background: var(--paper-2);
    }
    .group {
        display: flex;
        align-items: center;
        gap: var(--s-2);
    }
    .config {
        gap: var(--s-5);
        padding-left: var(--s-5);
        border-left: 1px solid var(--rule);
    }
    .tool {
        display: inline-flex;
        align-items: center;
        gap: 6px;
        height: 28px;
        padding: 0 var(--s-3);
        border: 1px solid var(--rule-strong);
        border-radius: var(--radius);
        background: var(--paper);
        font-weight: 500;
        cursor: pointer;
        white-space: nowrap;
    }
    .tool:hover:not(:disabled) {
        background: var(--band-strong);
    }
    .tool:disabled {
        color: var(--ink-3);
        cursor: not-allowed;
        opacity: 0.6;
    }
    .tool.primary {
        background: var(--accent);
        border-color: var(--accent);
        color: var(--on-accent);
        min-width: 76px;
    }
    .tool.primary:hover:not(:disabled) {
        background: var(--accent-ink);
    }
    .tool.icon-only {
        padding: 0 6px;
    }
    .select {
        display: inline-flex;
        align-items: center;
        gap: var(--s-3);
        color: var(--ink-2);
        font-weight: 500;
    }
    select {
        height: 26px;
        padding: 0 var(--s-2);
        border: 1px solid var(--rule-strong);
        border-radius: var(--radius);
        background: var(--paper);
        color: var(--ink);
    }
    select:disabled {
        opacity: 0.5;
    }
    .readout {
        margin-left: auto;
        display: flex;
        gap: var(--s-5);
        align-items: baseline;
        font-size: var(--t-sm);
        white-space: nowrap;
    }
    .k {
        color: var(--ink-3);
    }
    .state {
        font-family: var(--font-ui);
        color: var(--ink-2);
    }
    .state.running {
        color: var(--accent-ink);
    }
    .state.halted {
        color: var(--ink);
        font-weight: 600;
    }
    .stale {
        display: flex;
        align-items: center;
        gap: var(--s-4);
        padding: var(--s-2) var(--s-4);
        background: var(--warn-wash);
        color: var(--ink);
        border-bottom: 1px solid var(--rule);
    }
    .stale button {
        border: 1px solid var(--rule-strong);
        background: var(--paper);
        border-radius: var(--radius);
        padding: 2px var(--s-3);
        cursor: pointer;
    }
    .failure {
        padding: var(--s-6) var(--s-5);
        max-width: 60ch;
        color: var(--ink-2);
    }
    .failure p {
        margin: 0 0 var(--s-2);
    }
    .failure-title {
        color: var(--ink);
        font-weight: 600;
    }
    .body {
        flex: 1;
        min-height: 0;
        display: grid;
        grid-template-columns: minmax(0, 1fr) clamp(300px, 26vw, 380px);
        grid-template-rows: auto minmax(0, 1fr);
        grid-template-areas:
            'dp regs'
            'tl tabs';
    }
    .pane,
    .regs-pane,
    .side-tabs {
        min-width: 0;
        min-height: 0;
    }
    .datapath-pane {
        grid-area: dp;
        padding-bottom: var(--s-2);
        border-bottom: 1px dashed var(--rule-strong);
    }
    .timeline-pane {
        grid-area: tl;
        display: flex;
        flex-direction: column;
    }
    .regs-pane {
        grid-area: regs;
        display: flex;
        flex-direction: column;
        border-left: 1px dashed var(--rule-strong);
        border-bottom: 1px dashed var(--rule-strong);
    }
    .side-tabs {
        grid-area: tabs;
        min-height: 200px;
        border-left: 1px dashed var(--rule-strong);
    }
    .pane-head {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: var(--s-4);
        padding: var(--s-2) var(--s-4);
        min-height: 34px;
    }
    h2 {
        margin: 0;
        font-size: var(--t-md);
        font-weight: 600;
    }
    .legend {
        display: flex;
        align-items: center;
        gap: var(--s-2);
        font-size: var(--t-xs);
        color: var(--ink-3);
    }
    .k-cell {
        font-family: var(--font-mono);
        font-weight: 600;
        color: var(--ink-2);
        padding: 0 4px;
        border-radius: 2px;
        box-shadow: inset 0 0 0 1px var(--rule-strong);
        margin-left: var(--s-3);
    }
    .k-cell.stall {
        background: var(--warn-wash);
        box-shadow: inset 0 0 0 1px var(--warn);
        color: var(--warn-ink);
    }
    .k-cell.flush {
        text-decoration: line-through;
        color: var(--ink-3);
    }
    .pane-body {
        position: relative;
        flex: 1;
        min-height: 120px;
    }
    .console {
        position: absolute;
        inset: 0;
        margin: 0;
        padding: var(--s-3) var(--s-4);
        overflow: auto;
        white-space: pre-wrap;
        font-size: var(--t-code);
        line-height: 1.5;
    }
    .exit {
        color: var(--ink-3);
    }
    .placeholder {
        color: var(--ink-3);
        font-family: var(--font-ui);
        white-space: normal;
    }
    .events {
        position: absolute;
        inset: 0;
        margin: 0;
        padding: var(--s-2) 0;
        list-style: none;
        overflow: auto;
        font-size: var(--t-sm);
    }
    .events li {
        display: grid;
        grid-template-columns: 5ch 1fr;
        gap: var(--s-3);
        padding: 1px var(--s-4);
        line-height: 18px;
    }
    .events li.now {
        background: var(--accent-wash);
    }
    .events .c {
        color: var(--ink-3);
        text-align: right;
    }
    .events .placeholder {
        display: block;
    }
    .stats-scroll {
        position: absolute;
        inset: 0;
        overflow: auto;
    }

    @media (max-width: 1279px) {
        .sim {
            overflow-y: auto;
        }
        .body {
            flex: none;
            grid-template-columns: minmax(0, 1fr) 272px;
            grid-template-rows: auto 372px 300px;
            grid-template-areas:
                'dp dp'
                'tl regs'
                'tabs tabs';
        }
        .regs-pane {
            border-bottom: 0;
        }
        .side-tabs {
            border-left: 0;
            border-top: 1px dashed var(--rule-strong);
        }
        .readout {
            margin-left: 0;
        }
    }
    @media (max-width: 1023px) {
        .sim {
            overflow: visible;
        }
        .body {
            grid-template-columns: minmax(0, 1fr);
            grid-template-rows: auto 320px auto 320px;
            grid-template-areas: 'dp' 'tl' 'regs' 'tabs';
        }
        .regs-pane {
            border-left: 0;
            border-top: 1px dashed var(--rule-strong);
        }
    }
</style>
