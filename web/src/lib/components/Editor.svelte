<script lang="ts">
    import { autocompletion, closeBrackets, completionKeymap } from '@codemirror/autocomplete';
    import { defaultKeymap, history, historyKeymap, indentWithTab } from '@codemirror/commands';
    import { bracketMatching, indentUnit } from '@codemirror/language';
    import { lintGutter, lintKeymap, setDiagnostics } from '@codemirror/lint';
    import { highlightSelectionMatches, searchKeymap } from '@codemirror/search';
    import { Compartment, EditorSelection, EditorState, Prec } from '@codemirror/state';
    import { drawSelection, EditorView, highlightActiveLine, highlightActiveLineGutter, keymap, lineNumbers } from '@codemirror/view';
    import { onMount } from 'svelte';
    import type { Diagnostic, Vocabulary } from '../engine';
    import { riscvCompletion } from '../editor/completion';
    import { toLintDiagnostics, toOffsets } from '../editor/diagnostics';
    import { lineMarks, setLineMarks } from '../editor/line-marks';
    import { riscvLanguage } from '../editor/riscv-language';
    import { editorTheme } from '../editor/theme';

    interface Props {
        value: string;
        revision: number;
        diagnostics: Diagnostic[];
        symbols: string[];
        vocabulary: Vocabulary;
        hoverLine: number | null;
        pcLine: number | null;
        onedit: (text: string) => void;
        onhoverline: (line: number | null) => void;
        onsubmit: () => void;
    }
    let { value, revision, diagnostics, symbols, vocabulary, hoverLine, pcLine, onedit, onhoverline, onsubmit }: Props = $props();

    let host: HTMLDivElement;
    let view: EditorView | undefined = $state();
    let appliedRevision = -1;
    const language = new Compartment();

    export function reveal(line: number, column: number) {
        if (!view) return;
        const { from } = toOffsets(view.state.doc, { line, column, endLine: line, endColumn: column });
        view.dispatch({ selection: EditorSelection.cursor(from), effects: EditorView.scrollIntoView(from, { y: 'center' }) });
        view.focus();
    }

    onMount(() => {
        appliedRevision = revision;
        view = new EditorView({
            parent: host,
            state: EditorState.create({
                doc: value,
                extensions: [
                    lineNumbers(),
                    highlightActiveLineGutter(),
                    lintGutter(),
                    history(),
                    drawSelection(),
                    highlightActiveLine(),
                    bracketMatching(),
                    closeBrackets(),
                    highlightSelectionMatches(),
                    indentUnit.of('    '),
                    EditorState.tabSize.of(8),
                    language.of(riscvLanguage(vocabulary)),
                    autocompletion({
                        override: [
                            riscvCompletion(
                                () => symbols,
                                () => vocabulary,
                            ),
                        ],
                        icons: false,
                    }),
                    lineMarks((line) => onhoverline(line)),
                    editorTheme,
                    Prec.highest(keymap.of([{ key: 'Mod-Enter', run: () => (onsubmit(), true) }])),
                    keymap.of([...completionKeymap, ...defaultKeymap, ...historyKeymap, ...searchKeymap, ...lintKeymap, indentWithTab]),
                    EditorView.contentAttributes.of({ 'aria-label': 'Assembly source', spellcheck: 'false' }),
                    EditorView.updateListener.of((update) => {
                        if (update.docChanged) onedit(update.state.doc.toString());
                    }),
                ],
            }),
        });
        return () => view?.destroy();
    });

    $effect(() => {
        if (!view || revision === appliedRevision) return;
        appliedRevision = revision;
        view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: value } });
    });

    $effect(() => {
        const extension = riscvLanguage(vocabulary);
        view?.dispatch({ effects: language.reconfigure(extension) });
    });

    $effect(() => {
        if (!view) return;
        view.dispatch(setDiagnostics(view.state, toLintDiagnostics(view.state.doc, diagnostics)));
    });

    $effect(() => {
        if (!view) return;
        view.dispatch({ effects: setLineMarks.of({ hover: hoverLine, pc: pcLine }) });
    });

    $effect(() => {
        if (!view || pcLine === null || pcLine > view.state.doc.lines) return;
        view.dispatch({ effects: EditorView.scrollIntoView(view.state.doc.line(pcLine).from, { y: 'nearest', yMargin: 48 }) });
    });
</script>

<div class="editor" bind:this={host} data-testid="editor"></div>

<style>
    .editor {
        height: 100%;
        min-height: 0;
        overflow: hidden;
    }
    .editor :global(.cm-editor) {
        height: 100%;
    }
</style>
