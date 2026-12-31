<script lang="ts" generics="T extends string">
    import type { Snippet } from 'svelte';

    interface Tab {
        id: T;
        label: string;
        count?: number | undefined;
    }
    interface Props {
        tabs: Tab[];
        active: T;
        label: string;
        idPrefix: string;
        onchange: (id: T) => void;
        actions?: Snippet;
        children: Snippet;
    }
    let { tabs, active, label, idPrefix, onchange, actions, children }: Props = $props();
    let buttons: HTMLButtonElement[] = $state([]);

    function onkeydown(event: KeyboardEvent, index: number) {
        let next = index;
        if (event.key === 'ArrowRight') next = (index + 1) % tabs.length;
        else if (event.key === 'ArrowLeft') next = (index - 1 + tabs.length) % tabs.length;
        else if (event.key === 'Home') next = 0;
        else if (event.key === 'End') next = tabs.length - 1;
        else return;
        event.preventDefault();
        const tab = tabs[next];
        if (tab) {
            onchange(tab.id);
            buttons[next]?.focus();
        }
    }
</script>

<div class="tabs">
    <div class="bar">
        <div class="list" role="tablist" aria-label={label}>
            {#each tabs as tab, i (tab.id)}
                <button
                    bind:this={buttons[i]}
                    type="button"
                    role="tab"
                    id="{idPrefix}-tab-{tab.id}"
                    aria-selected={tab.id === active}
                    aria-controls="{idPrefix}-panel"
                    tabindex={tab.id === active ? 0 : -1}
                    onclick={() => onchange(tab.id)}
                    onkeydown={(e) => onkeydown(e, i)}
                >
                    {tab.label}
                    {#if tab.count !== undefined}<span class="count mono">{tab.count}</span>{/if}
                </button>
            {/each}
        </div>
        {#if actions}<div class="actions">{@render actions()}</div>{/if}
    </div>
    <div class="panel" role="tabpanel" id="{idPrefix}-panel" aria-labelledby="{idPrefix}-tab-{active}">
        {@render children()}
    </div>
</div>

<style>
    .tabs {
        display: flex;
        flex-direction: column;
        min-height: 0;
        height: 100%;
    }
    .bar {
        display: flex;
        align-items: stretch;
        justify-content: space-between;
        gap: var(--s-4);
        border-bottom: 1px solid var(--rule);
        background: var(--paper-2);
        padding: 0 var(--s-3);
        min-height: 34px;
        flex: none;
    }
    .list {
        display: flex;
        gap: var(--s-1);
        overflow-x: auto;
        scrollbar-width: none;
    }
    button {
        position: relative;
        border: 0;
        background: none;
        padding: 0 var(--s-3);
        color: var(--ink-3);
        font-weight: 500;
        cursor: pointer;
        display: inline-flex;
        align-items: center;
        gap: 6px;
        white-space: nowrap;
    }
    button:hover {
        color: var(--ink);
    }
    button[aria-selected='true'] {
        color: var(--ink);
        font-weight: 600;
    }
    button[aria-selected='true']::after {
        content: '';
        position: absolute;
        left: var(--s-3);
        right: var(--s-3);
        bottom: -1px;
        height: 2px;
        background: var(--ink);
    }
    button:focus-visible {
        outline-offset: -3px;
    }
    .count {
        font-size: var(--t-xs);
        color: var(--ink-3);
        font-weight: 400;
    }
    .actions {
        display: flex;
        align-items: center;
        gap: var(--s-2);
    }
    .panel {
        flex: 1;
        min-height: 0;
        position: relative;
    }
</style>
