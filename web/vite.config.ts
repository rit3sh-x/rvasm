import { svelte } from '@sveltejs/vite-plugin-svelte';
import { fileURLToPath } from 'node:url';
import { defineConfig } from 'vite';

const repoRoot = fileURLToPath(new URL('..', import.meta.url));

export default defineConfig({
    plugins: [svelte()],
    build: { target: 'es2022' },
    server: {
        fs: { allow: [repoRoot] },
    },
});
