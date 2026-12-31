import type { Diagnostic as LintDiagnostic } from '@codemirror/lint';
import type { Text } from '@codemirror/state';
import type { Diagnostic, Severity, SourceRange } from '../engine';

const LINT_SEVERITY: Record<Severity, LintDiagnostic['severity']> = {
    error: 'error',
    warning: 'warning',
    note: 'info',
};

function position(doc: Text, line: number, column: number): number {
    const l = doc.line(Math.min(Math.max(line, 1), doc.lines));
    return Math.min(l.from + Math.max(column, 1) - 1, l.to);
}

export function toOffsets(doc: Text, range: SourceRange): { from: number; to: number } {
    const from = position(doc, range.line, range.column);
    let to = position(doc, range.endLine, range.endColumn);
    if (to <= from) {
        const line = doc.lineAt(from);
        const rest = /^\S*/.exec(line.text.slice(from - line.from))?.[0].length ?? 0;
        to = Math.min(from + Math.max(rest, 1), line.to);
    }
    return { from, to: Math.max(to, from) };
}

function sameRange(a: SourceRange, b: SourceRange): boolean {
    return a.line === b.line && a.column === b.column && a.endLine === b.endLine && a.endColumn === b.endColumn;
}

function renderMessage(d: Diagnostic): () => Node {
    return () => {
        const root = document.createElement('div');
        root.className = `cm-rv-diag cm-rv-${d.severity}`;
        const msg = document.createElement('p');
        msg.className = 'cm-rv-diag-msg';
        msg.textContent = d.message;
        root.append(msg);
        for (const label of d.labels) {
            if (label.message === '') {
                continue;
            }
            const p = document.createElement('p');
            p.className = 'cm-rv-diag-label';
            p.textContent = `${label.range.line}:${label.range.column}  ${label.message}`;
            root.append(p);
        }
        if (d.help) {
            const help = document.createElement('p');
            help.className = 'cm-rv-diag-help';
            help.textContent = `help: ${d.help}`;
            root.append(help);
        }
        return root;
    };
}

export function toLintDiagnostics(doc: Text, diagnostics: readonly Diagnostic[]): LintDiagnostic[] {
    const out: LintDiagnostic[] = [];
    for (const d of diagnostics) {
        out.push({ ...toOffsets(doc, d.range), severity: LINT_SEVERITY[d.severity], message: d.message, renderMessage: renderMessage(d) });
        for (const label of d.labels) {
            if (sameRange(label.range, d.range)) {
                continue;
            }
            out.push({ ...toOffsets(doc, label.range), severity: 'hint', message: label.message || d.message, markClass: 'cm-rv-label' });
        }
    }
    return out;
}
