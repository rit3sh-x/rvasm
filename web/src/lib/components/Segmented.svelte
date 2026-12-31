<script lang="ts" generics="T extends string | number">
    interface Option {
        value: T;
        label: string;
        title?: string;
    }
    interface Props {
        options: Option[];
        value: T;
        label: string;
        onchange: (value: T) => void;
        size?: 'sm' | 'md';
    }
    let { options, value, label, onchange, size = 'md' }: Props = $props();

    let buttons: HTMLButtonElement[] = $state([]);

    function onkeydown(event: KeyboardEvent, index: number) {
        const delta = event.key === 'ArrowRight' || event.key === 'ArrowDown' ? 1 : event.key === 'ArrowLeft' || event.key === 'ArrowUp' ? -1 : 0;
        if (delta === 0) return;
        event.preventDefault();
        const next = (index + delta + options.length) % options.length;
        const option = options[next];
        if (option) {
            onchange(option.value);
            buttons[next]?.focus();
        }
    }
</script>

<div class="seg {size}" role="radiogroup" aria-label={label}>
    {#each options as option, i (option.value)}
        <button
            bind:this={buttons[i]}
            type="button"
            role="radio"
            aria-checked={option.value === value}
            tabindex={option.value === value ? 0 : -1}
            title={option.title}
            onclick={() => onchange(option.value)}
            onkeydown={(e) => onkeydown(e, i)}>{option.label}</button
        >
    {/each}
</div>

<style>
    .seg {
        display: inline-flex;
        border: 1px solid var(--rule-strong);
        border-radius: var(--radius);
        padding: 1px;
        gap: 1px;
        background: var(--paper);
    }
    button {
        border: 0;
        background: transparent;
        color: var(--ink-2);
        padding: 0 var(--s-4);
        height: 26px;
        border-radius: 3px;
        cursor: pointer;
        font-weight: 500;
        white-space: nowrap;
        transition:
            background-color var(--dur) var(--ease-out),
            color var(--dur) var(--ease-out);
    }
    .sm button {
        height: 22px;
        padding: 0 var(--s-3);
        font-size: var(--t-sm);
    }
    button:hover {
        color: var(--ink);
        background: var(--band);
    }
    button[aria-checked='true'] {
        background: var(--ink);
        color: var(--paper);
    }
    button:focus-visible {
        outline-offset: 2px;
    }
</style>
