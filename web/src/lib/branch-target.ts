import type { ListingLine, SymbolInfo, Vocabulary } from './engine';
import { hex, parseHex } from './format';

export function pcRelativeMnemonics(vocabulary: Vocabulary): ReadonlySet<string> {
    return new Set(vocabulary.mnemonics.filter((m) => m.operands.endsWith('label')).map((m) => m.name));
}

export function branchTargets(listing: readonly ListingLine[], symbols: readonly SymbolInfo[], pcRelative: ReadonlySet<string>): Map<ListingLine, string> {
    const labels = new Map<number, string>();
    for (const s of symbols) {
        if (s.kind === 'label' && s.section !== null) {
            const address = Number(parseHex(s.value));
            if (!labels.has(address)) {
                labels.set(address, s.name);
            }
        }
    }
    const out = new Map<ListingLine, string>();
    for (const line of listing) {
        const match = /^(\S+)\s.*?(-?\d+)$/.exec(line.disasm);
        if (!match || !pcRelative.has(match[1]!)) {
            continue;
        }
        const target = line.address + Number(match[2]);
        out.set(line, labels.get(target) ?? hex(target).slice(2));
    }
    return out;
}
