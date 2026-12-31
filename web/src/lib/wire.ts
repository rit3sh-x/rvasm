export type Point = readonly [x: number, y: number];

export interface WireShape {
    line: string;
    casing: string;
    tip: string;
}

const CORNER = 5;
const TIP_LENGTH = 6.5;
const TIP_HALF_WIDTH = 2.8;
const CASING_INSET = 4;

const distance = (a: Point, b: Point) => Math.hypot(b[0] - a[0], b[1] - a[1]);

function toward(a: Point, b: Point, by: number): Point {
    const t = by / (distance(a, b) || 1);
    return [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
}

const at = ([x, y]: Point) => `${+x.toFixed(2)} ${+y.toFixed(2)}`;

function rounded(points: readonly Point[]): string {
    let d = '';
    points.forEach((p, i) => {
        const before = points[i - 1];
        const after = points[i + 1];
        if (!before) {
            d = `M${at(p)}`;
        } else if (!after) {
            d += `L${at(p)}`;
        } else {
            const r = Math.min(CORNER, distance(before, p) / 2, distance(p, after) / 2);
            d += `L${at(toward(p, before, r))}Q${at(p)} ${at(toward(p, after, r))}`;
        }
    });
    return d;
}

export function wireShape(points: readonly Point[], arrow: boolean): WireShape {
    const start = points[0]!;
    const end = points.at(-1)!;
    const beforeEnd = points.at(-2)!;
    const base = toward(end, beforeEnd, TIP_LENGTH);
    const ux = (end[0] - base[0]) / TIP_LENGTH;
    const uy = (end[1] - base[1]) / TIP_LENGTH;
    const side = (k: number): Point => [base[0] - uy * k, base[1] + ux * k];
    const inner = points.slice(1, -1);
    return {
        line: rounded([start, ...inner, arrow ? toward(end, beforeEnd, TIP_LENGTH - 1) : end]),
        casing: rounded([toward(start, points[1]!, CASING_INSET), ...inner, toward(end, beforeEnd, CASING_INSET)]),
        tip: arrow ? `M${at(side(TIP_HALF_WIDTH))}L${at(end)}L${at(side(-TIP_HALF_WIDTH))}z` : '',
    };
}
