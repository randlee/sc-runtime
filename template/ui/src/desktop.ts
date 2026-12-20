import { invoke } from '@tauri-apps/api/core';
import { createApp } from 'vue';
import { tauriClient, type Host } from 'sc-runtime-ui';
import App from './App.vue';

function invokeRecord<T>(command: string, args: unknown): Promise<T> {
  if (typeof args !== 'object' || args === null || Array.isArray(args)) {
    return Promise.reject(new TypeError('Tauri command arguments must be an object'));
  }
  return invoke<T>(command, args as Record<string, unknown>);
}

const host: Host = { openExternal: async () => undefined };
createApp(App, { client: tauriClient(invokeRecord), host }).mount('#app');
