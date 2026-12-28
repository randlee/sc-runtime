import { flushPromises, mount } from '@vue/test-utils';
import { describe, expect, it } from 'vitest';
import WidgetForm from '../src/WidgetForm.vue';
import { fakeClient } from '@synaptic-canvas/runtime-ui';

describe('WidgetForm', () => {
  it('submits a widget and displays the result', async () => {
    let input: unknown;
    const client = fakeClient({ 'widget.create': value => { input = value; return { id: 'w1', name: 'a' }; } });
    const wrapper = mount(WidgetForm, { props: { client } });
    await wrapper.get('input[name="name"]').setValue('a');
    await wrapper.get('form').trigger('submit');
    await flushPromises();
    expect(input).toEqual({ name: 'a' });
    expect(wrapper.get('[data-testid="widget"]').text()).toContain('w1 a');
  });
  it('displays the failure message and recovery hints and clears both after success', async () => {
    let available = false;
    const client = fakeClient({ 'widget.create': () => available ? { id: 'w2', name: 'retry' } : ({
      version: '1', ok: false, data: null,
      error: { schema: 'sc-error/1', code: 'STORE.FAILED', class: 'UNAVAILABLE', severity: 'error',
        message: 'store is unavailable', details: {}, hints: ['Check the connection'], cause: [] }
    }) });
    const wrapper = mount(WidgetForm, { props: { client } });
    await wrapper.get('form').trigger('submit');
    await flushPromises();
    expect(wrapper.get('[data-testid="error"]').text()).toBe('store is unavailable');
    expect(wrapper.get('[data-testid="hints"]').text()).toContain('Check the connection');

    available = true;
    await wrapper.get('input[name="name"]').setValue('retry');
    await wrapper.get('form').trigger('submit');
    await flushPromises();
    expect(wrapper.get('[data-testid="widget"]').text()).toContain('w2 retry');
    expect(wrapper.find('[data-testid="error"]').exists()).toBe(false);
    expect(wrapper.find('[data-testid="hints"]').exists()).toBe(false);
  });
  it('displays failure envelopes', async () => {
    const client = fakeClient({});
    const wrapper = mount(WidgetForm, { props: { client } });
    await wrapper.get('form').trigger('submit');
    await flushPromises();
    expect(wrapper.get('[data-testid="error"]').text()).toContain('no handler for widget.create');
  });
});
