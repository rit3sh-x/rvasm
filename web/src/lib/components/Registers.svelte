<script lang="ts">
    import type { Vocabulary } from '../engine';
    import { formatRegister, type RegisterRadix } from '../format';
    import Segmented from './Segmented.svelte';

    interface Props {
        registers: string[];
        previous: string[];
        fregisters: string[] | null;
        vocabulary: Vocabulary;
    }
    let { registers, previous, fregisters, vocabulary }: Props = $props();

    let radix = $state<RegisterRadix>('hex');
    let file = $state<'x' | 'f'>('x');

    const values = $derived(file === 'f' && fregisters ? fregisters : registers);
    const names = $derived(file === 'f' ? vocabulary.floatRegisters : vocabulary.integerRegisters);
    const radixOptions: { value: RegisterRadix; label: string; title: string }[] = [
        { value: 'hex', label: 'Hex', title: 'Hexadecimal' },
        { value: 'unsigned', label: 'Dec', title: 'Unsigned decimal' },
        { value: 'signed', label: '±Dec', title: 'Signed decimal (two’s complement)' },
    ];
</script>

<section class="regs" aria-label="Registers">
    <header>
        <h2>Registers</h2>
        <div class="controls">
            {#if fregisters}
                <Segmented
                    size="sm"
                    label="Register file"
                    value={file}
                    options={[
                        { value: 'x', label: 'x' },
                        { value: 'f', label: 'f' },
                    ]}
                    onchange={(v) => (file = v)}
                />
            {/if}
            <Segmented size="sm" label="Number format" value={radix} options={radixOptions} onchange={(v) => (radix = v)} />
        </div>
    </header>
    {#if values.length === 0}
        <p class="empty">Registers appear once the program loads.</p>
    {:else}
        <ol class="grid mono">
            {#each values as value, i (i)}
                {@const changed = file === 'x' && previous[i] !== undefined && previous[i] !== value}
                <li
                    class:changed
                    class:band={Math.floor((i % 16) / 3) % 2 === 1}
                    class:zero={/^0x0+$/.test(value)}
                    aria-label="{file}{i} {names[i]} {formatRegister(value, radix)}{changed ? ', changed' : ''}"
                >
                    <span class="x">{file}{i}</span>
                    <span class="abi">{names[i]}</span>
                    <span class="v">{formatRegister(value, radix)}</span>
                </li>
            {/each}
        </ol>
    {/if}
</section>

<style>
    .regs {
        display: flex;
        flex-direction: column;
        min-height: 0;
        flex: 1;
        min-width: 0;
        container-type: inline-size;
    }
    header {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: var(--s-3);
        padding: var(--s-2) var(--s-3) var(--s-2) var(--s-4);
        border-bottom: 1px solid var(--rule);
        background: var(--paper-2);
        min-height: 34px;
    }
    h2 {
        margin: 0;
        font-size: var(--t-md);
        font-weight: 600;
    }
    .controls {
        display: flex;
        gap: var(--s-2);
    }
    .grid {
        list-style: none;
        margin: 0;
        padding: var(--s-1) 0;
        display: grid;
        grid-template-columns: 1fr 1fr;
        grid-template-rows: repeat(16, auto);
        grid-auto-flow: column;
        font-size: var(--t-sm);
        overflow: auto;
    }
    li {
        display: grid;
        grid-template-columns: 3.2ch 3.8ch 1fr;
        gap: var(--s-2);
        padding: 0 var(--s-3) 0 var(--s-4);
        line-height: 20px;
        transition: background-color 400ms var(--ease-out);
    }
    li:nth-child(n + 17) {
        border-left: 1px solid var(--rule);
    }
    li.band {
        background: var(--band);
    }
    .x {
        color: var(--ink-3);
    }
    .abi {
        color: var(--ink-2);
    }
    .v {
        text-align: right;
        white-space: nowrap;
        overflow: hidden;
        text-overflow: ellipsis;
    }
    .zero .v {
        color: var(--ink-3);
    }
    li.changed {
        background: var(--accent-wash);
        transition: none;
    }
    li.changed .v {
        color: var(--accent-ink);
        font-weight: 600;
    }
    .empty {
        margin: 0;
        padding: var(--s-4);
        color: var(--ink-3);
    }
    @container (max-width: 300px) {
        .x {
            display: none;
        }
        li {
            grid-template-columns: 4.6ch 1fr;
            padding: 0 var(--s-2) 0 var(--s-3);
        }
        header {
            flex-wrap: wrap;
        }
    }
</style>
