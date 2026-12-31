const PREFIX = 'rvasm:';

export function readStored(key: string): string | null {
    try {
        return localStorage.getItem(PREFIX + key);
    } catch {
        return null;
    }
}

export function writeStored(key: string, value: string): void {
    try {
        localStorage.setItem(PREFIX + key, value);
    } catch {
        // Storage full or disabled.
    }
}

export function readStoredChoice<T extends string>(key: string, choices: readonly T[], fallback: T): T {
    const value = readStored(key);
    return choices.find((c) => c === value) ?? fallback;
}
