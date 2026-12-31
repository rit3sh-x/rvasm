import type { AssembleResult, BuildElfResult, Engine, TargetInfo } from '../engine';
import { type Example, FIXTURE_EXAMPLES } from '../examples';
import { readStored, writeStored } from './persist';

const ASSEMBLE_DELAY_MS = 160;

export type View = 'assemble' | 'simulate';

export class Workspace {
    targets = $state.raw<TargetInfo[]>([]);
    readonly examples: Example[] = FIXTURE_EXAMPLES;

    source = $state('');
    target = $state('');
    view = $state<View>('assemble');
    result = $state.raw<AssembleResult | null>(null);
    vocabulary = $derived.by(() => this.engine.vocabulary(this.target));
    hoverLine = $state<number | null>(null);
    assembleMs = $state(0);
    revision = $state(0);

    #timer: ReturnType<typeof setTimeout> | undefined;

    constructor(private readonly engine: Engine) {
        this.targets = engine.listTargets();
        const first = this.examples[0];
        const storedSource = readStored('source');
        this.source = storedSource ?? first?.source ?? '';
        const wanted = (storedSource === null ? first?.target : readStored('target')) ?? 'rv32imc';
        this.target = this.#known(wanted) ?? this.#known('rv32imc') ?? this.targets[0]?.id ?? '';
        this.assembleNow();
    }

    get targetInfo(): TargetInfo | undefined {
        return this.targets.find((t) => t.id === this.target);
    }

    get diagnosticCounts() {
        const counts = { error: 0, warning: 0, note: 0 };
        for (const d of this.result?.diagnostics ?? []) {
            counts[d.severity]++;
        }
        return counts;
    }

    edit(source: string) {
        this.source = source;
        writeStored('source', source);
        clearTimeout(this.#timer);
        this.#timer = setTimeout(() => this.assembleNow(), ASSEMBLE_DELAY_MS);
    }

    setTarget(id: string) {
        const known = this.#known(id);
        if (known === null) {
            return;
        }
        this.target = known;
        writeStored('target', known);
        this.assembleNow();
    }

    loadExample(example: Example) {
        this.source = example.source;
        writeStored('source', example.source);
        this.revision++;
        if (example.target && this.#known(example.target) !== null) {
            this.setTarget(example.target);
        } else {
            this.assembleNow();
        }
    }

    #known(id: string): string | null {
        if (this.targets.some((t) => t.id === id)) {
            return id;
        }
        const info = this.engine.describeTarget(id);
        if (!info) {
            return null;
        }
        if (!this.targets.some((t) => t.id === info.id)) {
            this.targets = [...this.targets, info];
        }
        return info.id;
    }

    buildElf(): BuildElfResult {
        return this.engine.buildElf(this.source, this.target);
    }

    assembleNow() {
        clearTimeout(this.#timer);
        const t0 = performance.now();
        this.result = this.engine.assemble(this.source, this.target);
        this.assembleMs = performance.now() - t0;
    }
}
