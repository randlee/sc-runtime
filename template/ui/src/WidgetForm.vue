<script setup lang="ts">
import { ref } from 'vue';
import type { AppClient } from 'sc-runtime-ui';
const props = defineProps<{ client: AppClient }>();
const name = ref('');
const widget = ref<{ id: string; name: string }>();
const error = ref('');
async function submit() {
  const result = await props.client.call<{ name: string }, { id: string; name: string }>('widget.create', { name: name.value });
  if (result.ok) { widget.value = result.data; error.value = ''; }
  else { error.value = result.error.message; }
}
</script>
<template>
  <form @submit.prevent="submit"><label>Name <input v-model="name" name="name"></label><button data-testid="submit">Create</button></form>
  <p v-if="widget" data-testid="widget">{{ widget.id }} {{ widget.name }}</p>
  <p v-if="error" data-testid="error">{{ error }}</p>
</template>
