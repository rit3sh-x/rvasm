export type RegisterRadix = 'hex' | 'unsigned' | 'signed';

export function hex(value: number, digits = 8): string {
    return '0x' + (value >>> 0).toString(16).padStart(digits, '0');
}

export function hexByte(value: number): string {
    return value.toString(16).padStart(2, '0');
}

export function bytesHuman(bytes: number): string {
    if (bytes < 1024) {
        return `${bytes} B`;
    }
    if (bytes < 1024 * 1024) {
        return `${(bytes / 1024).toFixed(1)} KiB`;
    }
    return `${(bytes / (1024 * 1024)).toFixed(1)} MiB`;
}

export function parseHex(value: string): bigint {
    const digits = value.startsWith('0x') || value.startsWith('0X') ? value.slice(2) : value;
    return digits === '' ? 0n : BigInt('0x' + digits);
}

export function formatRegister(value: string, radix: RegisterRadix): string {
    const digits = value.replace(/^0x/i, '');
    const bits = BigInt(digits.length * 4);
    const raw = parseHex(value);
    switch (radix) {
        case 'hex':
            return '0x' + digits.toLowerCase();
        case 'unsigned':
            return raw.toString(10);
        case 'signed': {
            const signBit = 1n << (bits - 1n);
            return (raw & signBit ? raw - (1n << bits) : raw).toString(10);
        }
    }
}

export function parseAddress(input: string): number | null {
    const text = input.trim().toLowerCase().replace(/_/g, '');
    const decimal = text.startsWith('#');
    const digits = decimal ? text.slice(1) : text.replace(/^0x/, '');
    if (!(decimal ? /^[0-9]+$/ : /^[0-9a-f]+$/).test(digits)) {
        return null;
    }
    const value = Number.parseInt(digits, decimal ? 10 : 16);
    return value <= 0xffff_ffff ? value : null;
}

export function percent(ratio: number): string {
    return `${(ratio * 100).toFixed(1)}%`;
}
