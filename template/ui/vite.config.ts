import { existsSync } from 'node:fs';
import { defineConfig } from 'vite';
import vue from '@vitejs/plugin-vue';
const input: Record<string, string> = { index: 'index.html' };
if (existsSync('desktop.html')) input.desktop = 'desktop.html';
export default defineConfig({ plugins: [vue()], build: { rollupOptions: { input }, emptyOutDir: true } });
