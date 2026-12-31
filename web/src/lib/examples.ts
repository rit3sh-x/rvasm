export interface Example {
    id: string;
    name: string;
    target: string | null;
    source: string;
}

const files = import.meta.glob<string>('../../../fixtures/programs/*.s', {
    query: '?raw',
    import: 'default',
    eager: true,
});

const TARGET_LINE = /^\s*#\s*target:\s*([a-z0-9_]+)/i;

const UPPER = /^(?:rv\d+\w*|gcd|lcm|io|crc\d*|[a-z])$/;

function titleCase(stem: string): string {
    return stem
        .split(/[-_\s]+/)
        .filter(Boolean)
        .map((word, i) => (UPPER.test(word) ? word.toUpperCase() : i === 0 ? word[0]!.toUpperCase() + word.slice(1) : word))
        .join(' ');
}

export function parseExample(path: string, source: string): Example {
    const stem = path.split('/').pop()?.replace(/\.s$/, '') ?? path;
    const target = TARGET_LINE.exec(source.split('\n', 1)[0] ?? '')?.[1]?.toLowerCase() ?? null;
    return { id: stem, name: titleCase(stem), target, source };
}

export const FIXTURE_EXAMPLES: Example[] = Object.entries(files)
    .map(([path, source]) => parseExample(path, source))
    .sort((a, b) => a.name.localeCompare(b.name));
