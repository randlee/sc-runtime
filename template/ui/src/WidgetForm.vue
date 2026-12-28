<script setup lang="ts">
import { ref } from 'vue';
import type { AppClient } from '@synaptic-canvas/runtime-ui';
import type { components } from './api/types';
type CreateWidget = components['schemas']['CreateWidget'];
type Widget = components['schemas']['Widget'];
const props = defineProps<{ client: AppClient }>();
const name = ref('');
const widget = ref<Widget>();
const error = ref('');
const hints = ref<string[]>([]);
async function submit() {
  const result = await props.client.call<CreateWidget, Widget>('widget.create', { name: name.value });
  if (result.ok) { widget.value = result.data; error.value = ''; hints.value = []; }
  else { error.value = result.error.message; hints.value = result.error.hints; }
}
</script>
<template>
  <form @submit.prevent="submit"><label>Name <input v-model="name" name="name"></label><button data-testid="submit">Create</button></form>
  <p v-if="widget" data-testid="widget">{{ widget.id }} {{ widget.name }}</p>
  <p v-if="error" data-testid="error">{{ error }}</p>
  <ul v-if="hints.length" data-testid="hints"><li v-for="hint in hints" :key="hint">{{ hint }}</li></ul>
</template>
