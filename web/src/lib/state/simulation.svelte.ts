import type { BranchPrediction, Diagnostic, Engine, SimConfig, SimSnapshot, Simulator } from '../engine';
import { appendSnapshot, EMPTY_TIMELINE, type TimelineModel } from '../timeline';
import { readStored, writeStored } from './persist';

export const SPEEDS = [1, 4, 16, 64, Infinity] as const;
export type Speed = (typeof SPEEDS)[number];

export const PREDICTORS: { id: BranchPrediction; label: string }[] = [
    { id: 'none', label: 'None (stall)' },
    { id: 'static-not-taken', label: 'Static not-taken' },
    { id: '1-bit', label: '1-bit' },
    { id: '2-bit', label: '2-bit saturating' },
];

export interface LogEntry {
    cycle: number;
    text: string;
}

const LOG_LIMIT = 400;

function appendLog(log: LogEntry[], snap: SimSnapshot): LogEntry[] {
    if (snap.events.length === 0) {
        return log;
    }
    const next = log.concat(snap.events.map((text) => ({ cycle: snap.cycle, text })));
    return next.length > LOG_LIMIT ? next.slice(next.length - LOG_LIMIT) : next;
}

const RUN_TO_END_LIMIT = 200_000;
const MAX_SPEED_STEPS_PER_FRAME = 64;

export type SimStatus = 'unloaded' | 'paused' | 'running' | 'halted';

function readConfig(): SimConfig {
    const fallback: SimConfig = { pipeline: true, forwarding: true, branchPrediction: 'static-not-taken' };
    try {
        const parsed: unknown = JSON.parse(readStored('sim-config') ?? 'null');
        if (typeof parsed !== 'object' || parsed === null) {
            return fallback;
        }
        const p = parsed as Record<string, unknown>;
        return {
            pipeline: typeof p['pipeline'] === 'boolean' ? p['pipeline'] : fallback.pipeline,
            forwarding: typeof p['forwarding'] === 'boolean' ? p['forwarding'] : fallback.forwarding,
            branchPrediction: PREDICTORS.find((x) => x.id === p['branchPrediction'])?.id ?? fallback.branchPrediction,
        };
    } catch {
        return fallback;
    }
}

export class Simulation {
    config = $state<SimConfig>(readConfig());
    status = $state<SimStatus>('unloaded');
    speed = $state<Speed>(16);
    snapshot = $state.raw<SimSnapshot | null>(null);
    previousRegisters = $state.raw<string[]>([]);
    timeline = $state.raw<TimelineModel>(EMPTY_TIMELINE);
    failure = $state.raw<Diagnostic[]>([]);
    log = $state.raw<LogEntry[]>([]);
    loadedKey = $state('');

    #sim: Simulator | null = null;
    #loop: number | undefined;

    constructor(private readonly engine: Engine) {}

    load(source: string, target: string) {
        this.pause();
        this.#sim?.free();
        this.#sim = null;
        this.loadedKey = `${target}\n${source}`;
        const created = this.engine.createSimulator(source, target, $state.snapshot(this.config));
        if (!created.ok) {
            this.failure = created.diagnostics;
            this.status = 'unloaded';
            this.snapshot = null;
            this.timeline = EMPTY_TIMELINE;
            this.log = [];
            return;
        }
        this.failure = [];
        this.#sim = created.simulator;
        this.#show(created.simulator.snapshot(), true);
    }

    isStale(source: string, target: string): boolean {
        return this.loadedKey !== `${target}\n${source}`;
    }

    setConfig(patch: Partial<SimConfig>, source: string, target: string) {
        this.config = { ...this.config, ...patch };
        writeStored('sim-config', JSON.stringify(this.config));
        this.load(source, target);
    }

    step() {
        const sim = this.#sim;
        if (!sim || this.status === 'halted') {
            return;
        }
        this.#show(sim.step());
    }

    reset() {
        this.pause();
        const sim = this.#sim;
        if (sim) {
            this.#show(sim.reset(), true);
        }
    }

    runToEnd() {
        const sim = this.#sim;
        if (!sim) {
            return;
        }
        this.pause();
        const before = this.snapshot?.registers ?? [];
        let timeline = this.timeline;
        let log = this.log;
        let snap = sim.snapshot();
        for (let i = 0; i < RUN_TO_END_LIMIT && !snap.halted; i++) {
            snap = sim.step();
            timeline = appendSnapshot(timeline, snap);
            log = appendLog(log, snap);
        }
        this.previousRegisters = before;
        this.timeline = timeline;
        this.log = log;
        this.snapshot = snap;
        this.status = snap.halted ? 'halted' : 'paused';
    }

    toggleRun() {
        if (this.status === 'running') {
            this.pause();
        } else {
            this.play();
        }
    }

    play() {
        if (!this.#sim || this.status === 'halted' || this.status === 'running') {
            return;
        }
        this.status = 'running';
        let last = performance.now();
        let owed = 1;
        const tick = (now: number) => {
            if (this.status !== 'running') {
                return;
            }
            let steps = MAX_SPEED_STEPS_PER_FRAME;
            if (Number.isFinite(this.speed)) {
                owed += ((now - last) / 1000) * this.speed;
                steps = Math.min(Math.floor(owed), MAX_SPEED_STEPS_PER_FRAME);
                owed -= steps;
            }
            last = now;
            for (let i = 0; i < steps && this.status === 'running'; i++) {
                this.step();
            }
            if (this.status === 'running') {
                this.#loop = requestAnimationFrame(tick);
            }
        };
        this.#loop = requestAnimationFrame(tick);
    }

    pause() {
        if (this.#loop !== undefined) {
            cancelAnimationFrame(this.#loop);
        }
        this.#loop = undefined;
        if (this.status === 'running') {
            this.status = 'paused';
        }
    }

    readMemory(address: number, length: number): Uint8Array {
        return this.#sim?.readMemory(address, length) ?? new Uint8Array();
    }

    #show(snap: SimSnapshot, restart = false) {
        this.previousRegisters = restart ? snap.registers : (this.snapshot?.registers ?? snap.registers);
        this.timeline = appendSnapshot(restart ? EMPTY_TIMELINE : this.timeline, snap);
        this.log = appendLog(restart ? [] : this.log, snap);
        this.snapshot = snap;
        if (snap.halted) {
            this.pause();
            this.status = 'halted';
        } else if (this.status !== 'running') {
            this.status = 'paused';
        }
    }
}
