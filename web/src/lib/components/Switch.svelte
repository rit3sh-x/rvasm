<script lang="ts">
    interface Props {
        checked: boolean;
        label: string;
        disabled?: boolean;
        onchange: (checked: boolean) => void;
    }
    let { checked, label, disabled = false, onchange }: Props = $props();
</script>

<button type="button" role="switch" aria-checked={checked} {disabled} class="switch" onclick={() => onchange(!checked)}>
    <span class="track" aria-hidden="true"><span class="thumb"></span></span>
    <span class="label">{label}</span>
</button>

<style>
    .switch {
        display: inline-flex;
        align-items: center;
        gap: var(--s-3);
        border: 0;
        background: none;
        padding: var(--s-1) var(--s-2);
        margin: 0 calc(-1 * var(--s-2));
        border-radius: var(--radius);
        cursor: pointer;
        color: var(--ink-2);
        font-weight: 500;
        white-space: nowrap;
    }
    .switch:hover:not(:disabled) {
        color: var(--ink);
    }
    .switch:disabled {
        cursor: not-allowed;
        opacity: 0.5;
    }
    .track {
        width: 26px;
        height: 14px;
        border-radius: 7px;
        background: var(--rule-strong);
        position: relative;
        transition: background-color var(--dur) var(--ease-out);
    }
    .thumb {
        position: absolute;
        top: 2px;
        left: 2px;
        width: 10px;
        height: 10px;
        border-radius: 50%;
        background: var(--paper-raised);
        transition: transform var(--dur) var(--ease-out);
    }
    [aria-checked='true'] .track {
        background: var(--ink);
    }
    [aria-checked='true'] .thumb {
        transform: translateX(12px);
        background: var(--paper);
    }
    [aria-checked='true'] .label {
        color: var(--ink);
    }
</style>
