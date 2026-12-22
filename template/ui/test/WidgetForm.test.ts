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
  it('displays failure envelopes', async () => {
    const client = fakeClient({});
    const wrapper = mount(WidgetForm, { props: { client } });
    await wrapper.get('form').trigger('submit');
    await flushPromises();
    expect(wrapper.get('[data-testid="error"]').text()).toContain('no handler for widget.create');
  });
});
