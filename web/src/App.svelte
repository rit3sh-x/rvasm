<script lang="ts">
    import { loadEngine, type Engine } from './lib/engine';
    import AssembleOutput from './lib/components/AssembleOutput.svelte';
    import Editor from './lib/components/Editor.svelte';
    import ProblemsPanel from './lib/components/ProblemsPanel.svelte';
    import SimulateView from './lib/components/SimulateView.svelte';
    import TopBar from './lib/components/TopBar.svelte';
    import { Simulation } from './lib/state/simulation.svelte';
    import { Workspace } from './lib/state/workspace.svelte';

    let ws: Workspace | undefined = $state();
    let sim: Simulation | undefined = $state();
    let loadError = $state<string | null>(null);
    let editor: ReturnType<typeof Editor> | undefined = $state();

    loadEngine()
        .then((engine: Engine) => {
            ws = new Workspace(engine);
            sim = new Simulation(engine);
        })
        .catch((err: unknown) => {
            loadError = err instanceof Error ? err.message : String(err);
        });

    const lineByAddress = $derived(new Map(ws?.result?.listing.filter((l) => l.disasm !== '').map((l) => [l.address, l.line]) ?? []));
    const lineOf = (pc: number) => lineByAddress.get(pc) ?? null;
    const pcLine = $derived(ws?.view === 'simulate' && sim?.snapshot && !sim.snapshot.halted ? lineOf(sim.snapshot.pc) : null);
    const symbols = $derived(ws?.result?.symbols.map((s) => s.name) ?? []);

    function jump(line: number, column = 1) {
        editor?.reveal(line, column);
    }
</script>

{#if loadError}
    <div class="boot">
        <p class="boot-title">The assembler engine failed to load.</p>
        <p class="mono">{loadError}</p>
        <p>Reload the page. If it keeps failing, your browser may block WebAssembly.</p>
    </div>
{:else if !ws || !sim}
    <div class="boot" aria-busy="true"><p>Loading the assembler.</p></div>
{:else}
    {@const w = ws}
    {@const s = sim}
    <div class="app view-{w.view}">
        <TopBar ws={w} />
        <main class="work">
            <section class="source" aria-label="Source">
                <div class="editor-wrap">
                    <Editor
                        bind:this={editor}
                        value={w.source}
                        revision={w.revision}
                        diagnostics={w.result?.diagnostics ?? []}
                        {symbols}
                        vocabulary={w.vocabulary}
                        hoverLine={w.hoverLine}
                        {pcLine}
                        onedit={(text) => w.edit(text)}
                        onhoverline={(line) => (w.hoverLine = line)}
                        onsubmit={() => w.assembleNow()}
                    />
                </div>
                {#if w.view === 'assemble' || (w.result?.diagnostics.length ?? 0) > 0}
                    <div class="problems-wrap">
                        <ProblemsPanel diagnostics={w.result?.diagnostics ?? []} onjump={jump} />
                    </div>
                {/if}
            </section>
            <section class="out" aria-label={w.view === 'assemble' ? 'Assembler output' : 'Simulator'}>
                {#if w.view === 'assemble'}
                    <AssembleOutput ws={w} onjump={(l) => jump(l)} />
                {:else}
                    <SimulateView ws={w} sim={s} {lineOf} onjump={jump} />
                {/if}
            </section>
        </main>
    </div>
{/if}

<style>
    .app {
        height: 100%;
        display: grid;
        grid-template-rows: auto minmax(0, 1fr);
    }
    .work {
        display: grid;
        grid-template-columns: minmax(340px, 1fr) minmax(0, 1.2fr);
        min-height: 0;
    }
    .view-simulate .work {
        grid-template-columns: clamp(280px, 26vw, 420px) minmax(0, 1fr);
    }
    .source {
        display: flex;
        flex-direction: column;
        min-height: 0;
        min-width: 0;
        border-right: 1px dashed var(--rule-strong);
    }
    .editor-wrap {
        flex: 1;
        min-height: 0;
    }
    .problems-wrap {
        flex: none;
        max-height: 34%;
        display: flex;
        flex-direction: column;
        min-height: 0;
    }
    .out {
        min-width: 0;
        min-height: 0;
        position: relative;
    }
    .boot {
        display: grid;
        place-content: center;
        gap: var(--s-2);
        height: 100%;
        color: var(--ink-2);
        text-align: center;
    }
    .boot p {
        margin: 0;
    }
    .boot-title {
        color: var(--ink);
        font-weight: 600;
    }

    @media (max-width: 1023px) {
        .app {
            height: auto;
            min-height: 100%;
        }
        .work,
        .view-simulate .work {
            grid-template-columns: 1fr;
        }
        .source {
            border-right: 0;
            border-bottom: 1px solid var(--rule-strong);
            height: 55vh;
        }
        .out {
            min-height: 70vh;
        }
    }
</style>
