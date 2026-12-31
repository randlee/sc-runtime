<script setup lang="ts">
import { ref } from 'vue';
import './ai.css';
const prompt = ref('');
const submits = ref(0);
const text = ref('');
const messages = ref([{ id: 'assistant', role: 'assistant' as const, parts: [{ type: 'text' as const, text: '' }] }]);
function submit() { submits.value++; }
function append(chunk: string) { text.value += chunk; messages.value = [{ id: 'assistant', role: 'assistant', parts: [{ type: 'text', text: text.value }] }]; }
Object.assign(window, { spikeAppend: append });
</script>
<template>
  <UApp>
    <div data-testid="chat" style="height:320px; overflow:auto"><UChatMessages :messages="messages" status="streaming" /></div>
    <UChatPrompt v-model="prompt" @submit="submit"><template #footer><UChatPromptSubmit status="ready" /></template></UChatPrompt>
    <output data-testid="count">{{ submits }}</output>
  </UApp>
</template>
