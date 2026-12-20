import { createApp } from 'vue';
import { httpClient, type Host } from 'sc-runtime-ui';
import App from './App.vue';
const host: Host = { openExternal: async () => undefined };
createApp(App, { client: httpClient(), host }).mount('#app');
