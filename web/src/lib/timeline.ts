import type { SimSnapshot, StageName } from './engine';

export const STAGES: readonly StageName[] = ['IF', 'ID', 'EX', 'MEM', 'WB'];

export type CellState = 'run' | 'stall' | 'flush';

export interface TimelineCell {
    stage: StageName;
    state: CellState;
}

export interface TimelineRow {
    id: number;
    pc: number;
    disasm: string;
    start: number;
    cells: TimelineCell[];
    done: boolean;
}

export interface TimelineModel {
    rows: TimelineRow[];
    cycle: number;
    nextId: number;
}

export const EMPTY_TIMELINE: TimelineModel = { rows: [], cycle: -1, nextId: 0 };

const MAX_ROWS = 256;

function stageIndex(stage: StageName): number {
    return STAGES.indexOf(stage);
}

function lastStage(row: TimelineRow): number {
    const last = row.cells[row.cells.length - 1];
    return last ? stageIndex(last.stage) : -1;
}

export function appendSnapshot(model: TimelineModel, snap: SimSnapshot): TimelineModel {
    if (snap.cycle <= model.cycle) {
        return snap.cycle === 0 ? appendSnapshot(EMPTY_TIMELINE, snap) : model;
    }
    const rows = model.rows.slice();
    let nextId = model.nextId;
    const matched = new Set<number>();
    const activeIdx = rows.flatMap((row, i) => (row.done ? [] : [i]));

    for (let k = STAGES.length - 1; k >= 0; k--) {
        const slot = snap.pipeline[k];
        if (!slot || slot.bubble || slot.pc === null) {
            continue;
        }
        const cell: TimelineCell = {
            stage: slot.stage,
            state: slot.flushed ? 'flush' : slot.stalled ? 'stall' : 'run',
        };
        const want = slot.stalled ? [k, k - 1] : [k - 1, k];
        const hit = want
            .map((stage) => activeIdx.find((i) => !matched.has(i) && rows[i]?.pc === slot.pc && lastStage(rows[i]) === stage))
            .find((i) => i !== undefined);
        if (hit !== undefined) {
            const row = rows[hit]!;
            rows[hit] = { ...row, cells: [...row.cells, cell] };
            matched.add(hit);
        } else {
            rows.push({ id: nextId++, pc: slot.pc, disasm: slot.disasm, start: snap.cycle, cells: [cell], done: false });
            matched.add(rows.length - 1);
        }
    }

    for (const i of activeIdx) {
        if (!matched.has(i)) {
            rows[i] = { ...rows[i]!, done: true };
        }
    }

    rows.sort((a, b) => a.start - b.start || a.id - b.id);
    const overflow = rows.length - MAX_ROWS;
    return { rows: overflow > 0 ? rows.slice(overflow) : rows, cycle: snap.cycle, nextId };
}

export function cellAt(row: TimelineRow, cycle: number): TimelineCell | undefined {
    return row.cells[cycle - row.start];
}

export const STAGE_LETTER: Record<StageName, string> = { IF: 'F', ID: 'D', EX: 'X', MEM: 'M', WB: 'W' };
