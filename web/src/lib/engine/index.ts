import init, * as wasm from '../wasm/riscv_wasm';
import type { AssembleResult, BuildError, CreateError, Diagnostic, SimConfig, Simulator, TargetInfo, Vocabulary } from '../wasm/riscv_wasm';

export type {
    AssembleResult,
    AssembleStats,
    BranchPrediction,
    BuildError,
    CreateError,
    Diagnostic,
    DiagnosticLabel,
    ForwardPath,
    LineKind,
    ListingLine,
    MnemonicInfo,
    SectionInfo,
    SectionKind,
    Severity,
    SimConfig,
    SimSnapshot,
    SimStats,
    Simulator,
    SourceRange,
    StageName,
    StageSlot,
    SymbolInfo,
    TargetInfo,
    Vocabulary,
} from '../wasm/riscv_wasm';

export type CreateSimulatorResult = { ok: true; simulator: Simulator } | { ok: false; diagnostics: Diagnostic[] };

export type BuildElfResult = { ok: true; bytes: Uint8Array } | { ok: false; message: string; diagnostics: Diagnostic[] };

export interface Engine {
    listTargets(): TargetInfo[];
    describeTarget(id: string): TargetInfo | null;
    assemble(source: string, target: string): AssembleResult;
    vocabulary(target: string): Vocabulary;
    createSimulator(source: string, target: string, config: SimConfig): CreateSimulatorResult;
    buildElf(source: string, target: string): BuildElfResult;
}

function isBuildError(value: unknown): value is BuildError {
    return isCreateError(value) && typeof (value as Partial<BuildError>).message === 'string';
}

function isCreateError(value: unknown): value is CreateError {
    return typeof value === 'object' && value !== null && Array.isArray((value as Partial<CreateError>).diagnostics);
}

export function wasmEngine(): Engine {
    return {
        listTargets: wasm.listTargets,
        describeTarget(id) {
            try {
                return wasm.describeTarget(id);
            } catch {
                return null;
            }
        },
        assemble: wasm.assemble,
        vocabulary: wasm.vocabulary,
        createSimulator(source, target, config) {
            try {
                return { ok: true, simulator: wasm.Simulator.create(source, target, config) };
            } catch (error) {
                if (isCreateError(error)) {
                    return { ok: false, diagnostics: error.diagnostics };
                }
                throw error;
            }
        },
        buildElf(source, target) {
            try {
                return { ok: true, bytes: wasm.buildElf(source, target) };
            } catch (error) {
                if (isBuildError(error)) {
                    return { ok: false, message: error.message, diagnostics: error.diagnostics };
                }
                throw error;
            }
        },
    };
}

export async function loadEngine(): Promise<Engine> {
    await init();
    return wasmEngine();
}
