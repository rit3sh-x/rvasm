import { RangeSet, StateEffect, StateField, type Extension } from '@codemirror/state';
import { Decoration, type DecorationSet, EditorView, GutterMarker, gutterLineClass } from '@codemirror/view';

export interface LineMarks {
    hover: number | null;
    pc: number | null;
}

export const setLineMarks = StateEffect.define<LineMarks>();

class PcGutterClass extends GutterMarker {
    override elementClass = 'cm-rv-pc-gutter';
}
const pcGutter = new PcGutterClass();

interface MarkState {
    marks: LineMarks;
    deco: DecorationSet;
    gutter: RangeSet<GutterMarker>;
}

function build(view: { doc: EditorView['state']['doc'] }, marks: LineMarks): MarkState {
    const decos = [];
    const lineStart = (n: number | null) => (n !== null && n >= 1 && n <= view.doc.lines ? view.doc.line(n).from : null);
    const pc = lineStart(marks.pc);
    const hover = lineStart(marks.hover);
    if (hover !== null && hover !== pc) {
        decos.push(Decoration.line({ class: 'cm-rv-hover' }).range(hover));
    }
    if (pc !== null) {
        decos.push(Decoration.line({ class: 'cm-rv-pc' }).range(pc));
    }
    decos.sort((a, b) => a.from - b.from);
    return {
        marks,
        deco: Decoration.set(decos),
        gutter: RangeSet.of<GutterMarker>(pc === null ? [] : [pcGutter.range(pc)]),
    };
}

const field = StateField.define<MarkState>({
    create: (state) => build(state, { hover: null, pc: null }),
    update(value, tr) {
        let next = value;
        for (const e of tr.effects) {
            if (e.is(setLineMarks)) {
                next = build(tr.state, e.value);
            }
        }
        if (next === value && tr.docChanged) {
            next = build(tr.state, value.marks);
        }
        return next;
    },
    provide: (f) => [EditorView.decorations.from(f, (v) => v.deco), gutterLineClass.from(f, (v) => v.gutter)],
});

export function lineMarks(onHoverLine: (line: number | null) => void): Extension {
    let last: number | null = null;
    const emit = (line: number | null) => {
        if (line !== last) {
            last = line;
            onHoverLine(line);
        }
    };
    return [
        field,
        EditorView.domEventHandlers({
            mousemove(event, view) {
                const pos = view.posAtCoords({ x: event.clientX, y: event.clientY });
                emit(pos === null ? null : view.state.doc.lineAt(pos).number);
            },
            mouseleave() {
                emit(null);
            },
        }),
    ];
}
