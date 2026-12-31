import { createApp } from 'vue';
import { httpClient } from '@synaptic-canvas/runtime-ui';
import App from './App.vue';
if (location.search.includes('ai=1')) {
  Promise.all([import('./AiSpike.vue'), import('@nuxt/ui/vue-plugin'), import('vue-router')]).then(([{ default: AiSpike }, { default: ui }, { createRouter, createMemoryHistory }]) => {
    createApp(AiSpike).use(createRouter({ history: createMemoryHistory(), routes: [] })).use(ui).mount('#app');
  });
} else {
  createApp(App, { client: httpClient() }).mount('#app');
}
