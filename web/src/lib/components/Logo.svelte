<script lang="ts">
    let { size = 20 }: { size?: number } = $props();
</script>

<svg width={size} height={size} viewBox="0 0 24 24" aria-hidden="true" focusable="false">
    <rect x="2" y="4" width="11" height="4" rx="1" fill="currentColor" />
    <rect x="6.5" y="10" width="11" height="4" rx="1" fill="currentColor" opacity="0.62" />
    <rect x="11" y="16" width="11" height="4" rx="1" fill="var(--accent)" />
</svg>
