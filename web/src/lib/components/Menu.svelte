<script lang="ts" generics="T extends string">
    import type { Snippet } from 'svelte';

    interface Item {
        id: T;
        label: string;
        detail?: string | undefined;
        disabled?: boolean;
    }
    interface Props {
        id: string;
        label: string;
        items: Item[];
        empty?: string;
        align?: 'start' | 'end';
        onselect: (id: T) => void;
        trigger: Snippet;
    }
    let { id, label, items, empty = 'Nothing here', align = 'start', onselect, trigger }: Props = $props();

    let button: HTMLButtonElement | undefined = $state();
    let popover: HTMLDivElement | undefined = $state();
    let open = $state(false);
    let itemEls: HTMLButtonElement[] = $state([]);

    function place() {
        if (!button || !popover) return;
        const r = button.getBoundingClientRect();
        popover.style.top = `${r.bottom + 4}px`;
        if (align === 'end') {
            popover.style.left = 'auto';
            popover.style.right = `${document.documentElement.clientWidth - r.right}px`;
        } else {
            popover.style.left = `${r.left}px`;
            popover.style.right = 'auto';
        }
    }

    function ontoggle(event: ToggleEvent) {
        open = event.newState === 'open';
        if (open) {
            place();
            itemEls.find((el) => el && !el.disabled)?.focus();
        }
    }

    function choose(item: Item) {
        popover?.hidePopover();
        button?.focus();
        onselect(item.id);
    }

    function onkeydown(event: KeyboardEvent) {
        const enabled = itemEls.filter((el) => el && !el.disabled);
        const index = enabled.indexOf(document.activeElement as HTMLButtonElement);
        let next = -1;
        if (event.key === 'ArrowDown') next = (index + 1) % enabled.length;
        else if (event.key === 'ArrowUp') next = (index - 1 + enabled.length) % enabled.length;
        else if (event.key === 'Home') next = 0;
        else if (event.key === 'End') next = enabled.length - 1;
        else if (event.key === 'Escape' || event.key === 'Tab') {
            popover?.hidePopover();
            button?.focus();
            if (event.key === 'Escape') event.preventDefault();
            return;
        } else return;
        event.preventDefault();
        enabled[next]?.focus();
    }
</script>

<button bind:this={button} type="button" class="trigger" aria-haspopup="menu" aria-expanded={open} aria-controls={id} aria-label={label} popovertarget={id}>
    {@render trigger()}
</button>

<div bind:this={popover} {id} popover="auto" class="menu" role="menu" tabindex="-1" aria-label={label} {ontoggle} {onkeydown}>
    {#each items as item, i (item.id)}
        <button bind:this={itemEls[i]} type="button" role="menuitem" disabled={item.disabled} onclick={() => choose(item)}>
            <span class="label">{item.label}</span>
            {#if item.detail}<span class="detail mono">{item.detail}</span>{/if}
        </button>
    {:else}
        <p class="empty">{empty}</p>
    {/each}
</div>

<style>
    .trigger {
        display: inline-flex;
        align-items: center;
        gap: 6px;
        height: 28px;
        padding: 0 var(--s-3);
        border: 1px solid transparent;
        border-radius: var(--radius);
        background: none;
        color: var(--ink-2);
        font-weight: 500;
        cursor: pointer;
        white-space: nowrap;
    }
    .trigger:hover,
    .trigger[aria-expanded='true'] {
        color: var(--ink);
        background: var(--band);
    }
    .menu {
        position: fixed;
        inset: auto;
        margin: 0;
        min-width: 220px;
        max-width: 320px;
        max-height: min(420px, 70vh);
        overflow: auto;
        padding: var(--s-2);
        border: 1px solid var(--rule-strong);
        border-radius: var(--radius);
        background: var(--paper-raised);
        color: var(--ink);
        box-shadow: var(--shadow-pop);
    }
    .menu button {
        display: flex;
        width: 100%;
        align-items: baseline;
        justify-content: space-between;
        gap: var(--s-5);
        padding: 6px var(--s-3);
        border: 0;
        border-radius: 3px;
        background: none;
        text-align: left;
        cursor: pointer;
    }
    .menu button:hover,
    .menu button:focus-visible {
        background: var(--band-strong);
        outline: none;
    }
    .menu button:disabled {
        color: var(--ink-3);
        cursor: not-allowed;
    }
    .detail {
        color: var(--ink-3);
        font-size: var(--t-sm);
    }
    .empty {
        margin: 0;
        padding: var(--s-3);
        color: var(--ink-3);
    }
</style>
