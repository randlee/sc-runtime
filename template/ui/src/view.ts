import { createApp } from 'vue';
import { App } from '@modelcontextprotocol/ext-apps';
import { mcpClient } from '@synaptic-canvas/runtime-ui';
import Root from './App.vue';

const app = new App({ name: '{{project-name}}-view', version: '0.1.0' });
await app.connect();
const client = mcpClient((name, args) => app.callServerTool({ name, arguments: args as Record<string, unknown> }));
createApp(Root, { client }).mount('#app');
