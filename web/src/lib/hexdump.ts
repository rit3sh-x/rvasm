export interface HexRow {
    address: number;
    cells: (number | null)[];
    ascii: string;
}

export function printable(byte: number): string {
    return byte >= 0x20 && byte < 0x7f ? String.fromCharCode(byte) : '.';
}

export function hexDump(bytes: Uint8Array, base: number, width = 16): HexRow[] {
    const rows: HexRow[] = [];
    if (bytes.length === 0) {
        return rows;
    }
    const start = base - (base % width);
    const end = base + bytes.length;
    for (let rowAddr = start; rowAddr < end; rowAddr += width) {
        const cells: (number | null)[] = [];
        let ascii = '';
        for (let col = 0; col < width; col++) {
            const addr = rowAddr + col;
            const byte = addr >= base && addr < end ? bytes[addr - base] : undefined;
            cells.push(byte ?? null);
            ascii += byte === undefined ? ' ' : printable(byte);
        }
        rows.push({ address: rowAddr, cells, ascii });
    }
    return rows;
}
