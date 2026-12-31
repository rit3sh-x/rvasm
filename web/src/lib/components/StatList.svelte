<script lang="ts">
    import type { StatGroup } from '../stats';

    let { groups }: { groups: StatGroup[] } = $props();
</script>

<div class="stats">
    {#each groups as group (group.title)}
        <section>
            <h3>{group.title}</h3>
            <dl>
                {#each group.rows as row (row.label)}
                    <div class="row" title={row.hint}>
                        <dt>{row.label}</dt>
                        <dd class="mono">{row.value}</dd>
                    </div>
                {/each}
            </dl>
        </section>
    {/each}
</div>

<style>
    .stats {
        display: grid;
        grid-template-columns: repeat(auto-fill, minmax(220px, 1fr));
        gap: var(--s-5) var(--s-6);
        padding: var(--s-4);
    }
    h3 {
        margin: 0 0 var(--s-2);
        font-size: var(--t-sm);
        font-weight: 600;
        color: var(--ink-2);
        padding-bottom: var(--s-2);
        border-bottom: 1px dashed var(--rule-strong);
    }
    dl {
        margin: 0;
    }
    .row {
        display: flex;
        justify-content: space-between;
        align-items: baseline;
        gap: var(--s-4);
        line-height: var(--row);
    }
    dt {
        color: var(--ink-2);
    }
    dd {
        margin: 0;
        font-size: var(--t-code);
        color: var(--ink);
    }
</style>
