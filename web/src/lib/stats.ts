import type { AssembleResult, SimStats } from './engine';
import { percent } from './format';

export interface StatGroup {
    title: string;
    rows: { label: string; value: string; hint?: string }[];
}

export function assemblyStats(result: AssembleResult, assembleMs: number): StatGroup[] {
    const { instructions, compressed, textBytes, dataBytes } = result.stats;
    const pseudo = new Set(result.listing.filter((l) => l.pseudo).map((l) => l.line)).size;
    return [
        {
            title: 'Code',
            rows: [
                { label: 'Instructions', value: String(instructions) },
                { label: 'Compressed (RVC)', value: `${compressed}  ${instructions === 0 ? '' : percent(compressed / instructions)}` },
                { label: 'Pseudo-instructions expanded', value: String(pseudo) },
                { label: '.text size', value: `${textBytes} B` },
                { label: 'Average instruction size', value: instructions === 0 ? '-' : `${(textBytes / instructions).toFixed(2)} B` },
            ],
        },
        {
            title: 'Data',
            rows: [
                { label: 'Data bytes', value: `${dataBytes} B` },
                { label: 'Sections', value: String(result.sections.length) },
                { label: 'Symbols', value: String(result.symbols.length) },
                { label: 'Global symbols', value: String(result.symbols.filter((s) => s.binding === 'global').length) },
            ],
        },
        {
            title: 'Run',
            rows: [
                { label: 'Target', value: result.target },
                { label: 'Entry point', value: '0x' + result.entry.toString(16).padStart(8, '0') },
                { label: 'Diagnostics', value: String(result.diagnostics.length) },
                { label: 'Assembled in', value: `${assembleMs.toFixed(2)} ms` },
            ],
        },
    ];
}

export function simulationStats(s: SimStats): StatGroup[] {
    return [
        {
            title: 'Throughput',
            rows: [
                { label: 'Cycles', value: String(s.cycles) },
                { label: 'Retired', value: String(s.instructionsRetired) },
                { label: 'CPI', value: s.instructionsRetired === 0 ? '-' : s.cpi.toFixed(3) },
                { label: 'IPC', value: s.cycles === 0 ? '-' : (s.instructionsRetired / s.cycles).toFixed(3) },
            ],
        },
        {
            title: 'Hazards',
            rows: [
                { label: 'Stall cycles', value: String(s.stalls) },
                { label: 'Data hazards', value: String(s.dataHazards) },
                { label: 'Control hazards', value: String(s.controlHazards) },
                { label: 'Flushes', value: String(s.flushes) },
            ],
        },
        {
            title: 'Branches',
            rows: [
                { label: 'Branches', value: String(s.branches) },
                { label: 'Mispredicted', value: String(s.mispredictions) },
                { label: 'Accuracy', value: s.branches === 0 ? '-' : percent(s.predictionAccuracy) },
            ],
        },
        {
            title: 'Mix',
            rows: [
                { label: 'ALU', value: String(s.alu) },
                { label: 'Loads', value: String(s.loads) },
                { label: 'Stores', value: String(s.stores) },
                { label: 'Control flow', value: String(s.controlFlow) },
            ],
        },
    ];
}
