import { HighlightStyle, StreamLanguage, type StringStream, syntaxHighlighting } from '@codemirror/language';
import { tags as t } from '@lezer/highlight';
import type { Vocabulary } from '../engine';

interface State {
    atStatementStart: boolean;
}

function readWord(stream: StringStream): string {
    stream.eatWhile(/[\w.$]/);
    return stream.current();
}

function riscv(mnemonics: ReadonlySet<string>, registers: ReadonlySet<string>, relocOperators: ReadonlySet<string>) {
    return StreamLanguage.define<State>({
        name: 'riscv',
        startState: () => ({ atStatementStart: true }),
        token(stream, state) {
            if (stream.sol()) {
                state.atStatementStart = true;
            }
            if (stream.eatSpace()) {
                return null;
            }

            if (stream.match('#') || stream.match('//')) {
                stream.skipToEnd();
                return 'comment';
            }
            if (stream.match('/*')) {
                while (!stream.eol() && !stream.match('*/')) {
                    stream.next();
                }
                return 'comment';
            }
            if (stream.match(/^"(?:[^"\\]|\\.)*"?/)) {
                return 'string';
            }
            if (stream.match(/^'(?:[^'\\]|\\.)'?/)) {
                return 'string';
            }
            const operator = stream.match(/^%\w+/, false) as RegExpMatchArray | null;
            if (operator && relocOperators.has(operator[0]) && stream.match(operator[0])) {
                return 'macroName';
            }
            if (stream.match(/^-?(?:0x[0-9a-f_]+|0b[01_]+|0o[0-7_]+|\d[\d_]*)\b/i)) {
                return 'number';
            }
            if (stream.match(/^\d+[bf]\b/)) {
                return 'labelName';
            }

            const ch = stream.peek();
            if (ch === undefined) {
                return null;
            }
            if (/[\w.$]/.test(ch)) {
                const word = readWord(stream);
                if (stream.peek() === ':') {
                    stream.next();
                    return 'labelName';
                }
                const lower = word.toLowerCase();
                if (state.atStatementStart) {
                    state.atStatementStart = false;
                    if (word.startsWith('.')) {
                        return 'keyword';
                    }
                    return mnemonics.has(lower) || mnemonics.has(lower.replace(/\.(?:aq|rl|aqrl)$/, '')) ? 'operatorKeyword' : 'invalid';
                }
                if (registers.has(word)) {
                    return 'variableName.special';
                }
                return 'variableName';
            }
            stream.next();
            return /[(),]/.test(ch) ? 'punctuation' : 'operator';
        },
        languageData: { commentTokens: { line: '#' } },
    });
}

const style = HighlightStyle.define([
    { tag: t.comment, color: 'var(--syn-comment)', fontStyle: 'italic' },
    { tag: t.operatorKeyword, color: 'var(--syn-mnemonic)', fontWeight: '600' },
    { tag: t.keyword, color: 'var(--syn-directive)' },
    { tag: t.labelName, color: 'var(--syn-label)', fontWeight: '600' },
    { tag: t.special(t.variableName), color: 'var(--syn-register)' },
    { tag: t.variableName, color: 'var(--syn-symbol)' },
    { tag: t.number, color: 'var(--syn-number)' },
    { tag: t.string, color: 'var(--syn-string)' },
    { tag: t.macroName, color: 'var(--syn-modifier)', fontWeight: '600' },
    { tag: t.punctuation, color: 'var(--syn-punct)' },
    { tag: t.operator, color: 'var(--syn-punct)' },
    { tag: t.invalid, color: 'var(--syn-invalid)', textDecoration: 'underline dotted' },
]);

export function riscvLanguage(vocabulary: Vocabulary) {
    const mnemonics = new Set([...vocabulary.mnemonics.map((m) => m.name), ...vocabulary.pseudos]);
    return [riscv(mnemonics, new Set(vocabulary.registerNames), new Set(vocabulary.relocOperators)), syntaxHighlighting(style)];
}
