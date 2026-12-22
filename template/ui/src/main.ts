import { createApp } from 'vue';
import { httpClient } from '@synaptic-canvas/runtime-ui';
import App from './App.vue';
createApp(App, { client: httpClient() }).mount('#app');
