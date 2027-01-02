<script setup lang="ts">
import type { AppClient } from '@synaptic-canvas/runtime-ui';
import WidgetForm from './WidgetForm.vue';
{% if ai %}import { AiPanel } from '@synaptic-canvas/runtime-ui/ai';{% endif %}
defineProps<{ client: AppClient }>();
</script>
<template><main data-ready="true"><h1>Widgets</h1><WidgetForm :client="client" />{% if ai %}<AiPanel :client="client" />{% endif %}</main></template>
