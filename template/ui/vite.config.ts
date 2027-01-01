import { existsSync } from 'node:fs';
import { defineConfig } from 'vite';
import vue from '@vitejs/plugin-vue';
{% if ai %}import ui from '@nuxt/ui/vite';
{% endif %}const input: Record<string, string> = { index: 'index.html' };
if (existsSync('desktop.html')) input.desktop = 'desktop.html';
export default defineConfig({ {% if ai %}resolve: { dedupe: ['vue', '@nuxt/ui'] }, {% endif %}plugins: [vue(){% if ai %}, ui({ router: false }){% endif %}], build: { rollupOptions: { input }, emptyOutDir: true } });
