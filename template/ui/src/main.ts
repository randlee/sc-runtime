import { createApp } from 'vue';
import { httpClient } from 'sc-runtime-ui';
import App from './App.vue';
createApp(App, { client: httpClient() }).mount('#app');
