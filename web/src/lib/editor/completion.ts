import type { Completion, CompletionContext, CompletionResult } from '@codemirror/autocomplete';
import type { Vocabulary } from '../engine';

interface VocabularyOptions {
    mnemonics: Completion[];
    operands: Completion[];
    directives: Completion[];
    optionArgs: Completion[];
    relocOperators: Completion[];
}

const cache = new WeakMap<Vocabulary, VocabularyOptions>();

function optionsFor(vocabulary: Vocabulary): VocabularyOptions {
    const cached = cache.get(vocabulary);
    if (cached) {
        return cached;
    }
    const instructions = new Set(vocabulary.mnemonics.map((m) => m.name));
    const floats = new Set(vocabulary.floatRegisters);
    const options: VocabularyOptions = {
        mnemonics: [
            ...vocabulary.mnemonics.map((m) => ({ label: m.name, detail: m.operands, info: m.extension, type: 'keyword' })),
            ...vocabulary.pseudos.filter((label) => !instructions.has(label)).map((label) => ({ label, detail: 'pseudo', type: 'keyword' })),
        ],
        operands: [
            ...vocabulary.registerNames.map((label) => ({
                label,
                type: 'variable',
                boost: floats.has(label) || /^f\d+$/.test(label) ? -2 : /^x\d+$/.test(label) ? -1 : 0,
            })),
            ...vocabulary.csrs.map((label) => ({ label, type: 'constant', boost: -3 })),
        ],
        directives: vocabulary.directives.map((label) => ({ label, type: 'namespace' })),
        optionArgs: vocabulary.optionArgs.map((label) => ({ label, type: 'constant' })),
        relocOperators: vocabulary.relocOperators.map((label) => ({ label, type: 'function', apply: `${label}(` })),
    };
    cache.set(vocabulary, options);
    return options;
}

export function riscvCompletion(symbols: () => readonly string[], vocabulary: () => Vocabulary) {
    return (ctx: CompletionContext): CompletionResult | null => {
        const word = ctx.matchBefore(/[%.\w$]*/);
        if (!word || (word.from === word.to && !ctx.explicit)) {
            return null;
        }
        const line = ctx.state.doc.lineAt(ctx.pos);
        const before = line.text.slice(0, word.from - line.from);
        if (/#|\/\//.test(before)) {
            return null;
        }
        const statement = before.replace(/^\s*(?:[\w.$]+:\s*)*/, '');
        const { mnemonics, operands, directives, optionArgs, relocOperators } = optionsFor(vocabulary());

        if (statement.trim() === '') {
            return { from: word.from, options: word.text.startsWith('.') ? directives : mnemonics, validFor: /^[.\w]*$/ };
        }
        if (/^\.option\s+$/.test(statement)) {
            return { from: word.from, options: optionArgs };
        }
        if (word.text.startsWith('%')) {
            return { from: word.from, options: relocOperators };
        }
        const symbolOptions: Completion[] = symbols().map((label) => ({ label, type: 'text', boost: 1 }));
        return { from: word.from, options: [...operands, ...symbolOptions, ...relocOperators], validFor: /^[%\w$]*$/ };
    };
}
