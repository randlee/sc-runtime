<script setup lang="ts">
import type { AppClient, Host } from 'sc-runtime-ui';
import WidgetForm from './WidgetForm.vue';
defineProps<{ client: AppClient; host: Host }>();
</script>
<template><main><h1>Widgets</h1><WidgetForm :client="client" /></main></template>
