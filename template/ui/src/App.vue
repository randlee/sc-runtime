<script setup lang="ts">
import type { AppClient } from 'sc-runtime-ui';
import WidgetForm from './WidgetForm.vue';
defineProps<{ client: AppClient }>();
</script>
<template><main data-ready="true"><h1>Widgets</h1><WidgetForm :client="client" /></main></template>
