import { existsSync } from 'node:fs';
import { defineConfig } from 'vite';
import vue from '@vitejs/plugin-vue';
import ui from '@nuxt/ui/vite';
const input: Record<string, string> = { index: 'index.html' };
if (existsSync('desktop.html')) input.desktop = 'desktop.html';
export default defineConfig({ plugins: [vue(), ui({ ui: { colors: { primary: 'green', neutral: 'slate' } } })], build: { rollupOptions: { input }, emptyOutDir: true } });
