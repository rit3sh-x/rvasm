<script lang="ts" module>
    const PATHS = {
        step: 'M6 5v14 M10 6.5l8 5.5-8 5.5z',
        play: 'M7 5.5l11 6.5-11 6.5z',
        pause: 'M8 5.5v13 M16 5.5v13',
        reset: 'M5 12a7 7 0 1 0 2.05-4.95 M5 5v4.2h4.2',
        end: 'M5 6l7 6-7 6z M12 6l7 6-7 6z M20 5.5v13',
        sun: 'M12 4v1.5 M12 18.5V20 M4 12h1.5 M18.5 12H20 M6.3 6.3l1.1 1.1 M16.6 16.6l1.1 1.1 M6.3 17.7l1.1-1.1 M16.6 7.4l1.1-1.1 M12 8.5a3.5 3.5 0 1 0 0 7a3.5 3.5 0 1 0 0-7z',
        moon: 'M18.5 14.5A7 7 0 0 1 9.5 5.5a7 7 0 1 0 9 9z',
        system: 'M4 5.5h16v10H4z M9 19h6 M12 15.5V19',
        download: 'M12 4.5v10 M7.5 10.5l4.5 4.5 4.5-4.5 M5 19.5h14',
        chevron: 'M7 10l5 5 5-5',
        sort: 'M8 9l4-4 4 4 M8 15l4 4 4-4',
        book: 'M5 5.5A1.5 1.5 0 0 1 6.5 4H19v14H6.5A1.5 1.5 0 0 0 5 19.5z M5 19.5A1.5 1.5 0 0 0 6.5 21H19',
        error: 'M12 4.5a7.5 7.5 0 1 0 0 15a7.5 7.5 0 1 0 0-15z M12 8.5v4.5 M12 15.6v.1',
        warning: 'M12 4.5l8 14H4z M12 10v3.8 M12 16.3v.1',
        note: 'M12 4.5a7.5 7.5 0 1 0 0 15a7.5 7.5 0 1 0 0-15z M12 11v5 M12 8.2v.1',
        check: 'M5.5 12.5l4 4 9-9',
        follow: 'M12 4.5v15 M5 12h14 M12 8.5a3.5 3.5 0 1 0 0 7a3.5 3.5 0 1 0 0-7z',
        search: 'M10.5 5a5.5 5.5 0 1 0 0 11a5.5 5.5 0 1 0 0-11z M14.6 14.6L19 19',
    } as const;
    export type IconName = keyof typeof PATHS;
</script>

<script lang="ts">
    interface Props {
        name: IconName;
        size?: number;
    }
    let { name, size = 16 }: Props = $props();
</script>

<svg
    class="icon"
    width={size}
    height={size}
    viewBox="0 0 24 24"
    fill="none"
    stroke="currentColor"
    stroke-width="1.7"
    stroke-linecap="round"
    stroke-linejoin="round"
    aria-hidden="true"
    focusable="false"
>
    <path d={PATHS[name]} />
</svg>

<style>
    .icon {
        flex: none;
        display: block;
    }
</style>
