import { invoke } from '@tauri-apps/api/core';
import { createApp } from 'vue';
import { tauriClient, type Host } from 'sc-runtime-ui';
import App from './App.vue';

const host: Host = { openExternal: async () => undefined };
createApp(App, { client: tauriClient(invoke), host }).mount('#app');
