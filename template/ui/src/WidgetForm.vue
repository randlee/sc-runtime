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
async function submit() {
  const result = await props.client.call<CreateWidget, Widget>('widget.create', { name: name.value });
  if (result.ok) { widget.value = result.data; error.value = ''; }
  else { error.value = result.error.message; }
}
</script>
<template>
  <form @submit.prevent="submit"><label>Name <input v-model="name" name="name"></label><button data-testid="submit">Create</button></form>
  <p v-if="widget" data-testid="widget">{{ widget.id }} {{ widget.name }}</p>
  <p v-if="error" data-testid="error">{{ error }}</p>
</template>
