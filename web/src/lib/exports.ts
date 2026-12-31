import type { AssembleResult, ListingLine } from './engine';
import { hex } from './format';

export interface ExportFile {
    name: string;
    mime: string;
    data: Uint8Array | string;
}

function textSection(result: AssembleResult) {
    return result.sections.find((s) => s.kind === 'text');
}

export function toBinary(result: AssembleResult): ExportFile {
    return { name: 'program.bin', mime: 'application/octet-stream', data: textSection(result)?.bytes ?? new Uint8Array() };
}

export function toHex(result: AssembleResult): ExportFile {
    const lines = result.listing.filter((l) => l.section === '.text' && l.disasm !== '').map((l) => `${hex(l.address).slice(2)}: ${l.hex}`);
    return { name: 'program.hex', mime: 'text/plain', data: lines.join('\n') + '\n' };
}

export function listingText(listing: readonly ListingLine[], target: string): string {
    const head = `# rvasm listing, target ${target}\n# address   bytes      disassembly                 line  source\n`;
    let section = '';
    let out = head;
    for (const l of listing) {
        if (l.section !== section) {
            section = l.section;
            out += `\n${section}\n`;
        }
        const dis = l.disasm === '' ? '' : l.disasm;
        out += `${hex(l.address).slice(2)}  ${l.hex.padEnd(9)}  ${dis.padEnd(26)}${l.pseudo ? '*' : ' '} ${String(l.line).padStart(4)}  ${l.source}\n`;
    }
    return out;
}

export function toListing(result: AssembleResult): ExportFile {
    return { name: 'program.lst.txt', mime: 'text/plain', data: listingText(result.listing, result.target) };
}

export function download(file: ExportFile): void {
    const blob = new Blob([file.data as BlobPart], { type: file.mime });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = file.name;
    a.click();
    setTimeout(() => URL.revokeObjectURL(url), 0);
}
