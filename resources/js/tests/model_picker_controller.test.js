import { Application } from '@hotwired/stimulus';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';

import DropdownController from '../controllers/dropdown_controller';
import ModelPickerController from '../controllers/model_picker_controller';

let application;
let requests;

function option(provider, label, { checked = false, disabled = false, web = true } = {}) {
  return `<button type="button" role="menuitemradio" aria-checked="${checked}" ${disabled ? 'disabled' : ''}
        data-model-picker-target="option" data-model-picker-provider-param="${provider}" data-model-picker-label-param="${label}"
        data-model-picker-web-param="${web}"
        data-action="model-picker#choose dropdown#close"><span data-logo><svg data-name="${provider}"></svg></span>${label}</button>`;
}

async function render() {
  document.body.innerHTML = `
        <form data-controller="dropdown model-picker" data-model-picker-url-value="/chats/1/model">
            <input type="hidden" name="provider" value="openai" data-model-picker-target="input">
            <button type="button" aria-expanded="false" data-dropdown-target="button" data-action="dropdown#toggle model-picker#focusChosen">
                <span data-model-picker-target="logo"><svg data-name="openai"></svg></span>
                <span data-model-picker-target="label">OpenAI</span>
            </button>
            <div hidden role="menu" data-dropdown-target="menu" data-action="keydown->model-picker#navigate">
                ${option('anthropic', 'Anthropic')}
                ${option('openai', 'OpenAI', { checked: true })}
                ${option('gemini', 'Gemini', { disabled: true })}
                ${option('deepseek', 'DeepSeek', { web: false })}
            </div>
            <input type="checkbox" name="web" checked data-model-picker-target="web">
        </form>
    `;

  await new Promise((resolve) => setTimeout(resolve));

  return {
    input: document.querySelector('input'),
    web: document.querySelector('[name="web"]'),
    button: document.querySelector('[data-dropdown-target="button"]'),
    label: document.querySelector('[data-model-picker-target="label"]'),
    logo: document.querySelector('[data-model-picker-target="logo"]'),
    menu: document.querySelector('[role="menu"]'),
    options: Object.fromEntries(
      Array.from(document.querySelectorAll('[role="menuitemradio"]'), (item) => [
        item.dataset.modelPickerProviderParam,
        item,
      ]),
    ),
  };
}

function press(element, key) {
  element.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true }));
}

beforeEach(() => {
  document.head.innerHTML = '<meta name="csrf-token" content="token">';
  requests = [];
  vi.stubGlobal('fetch', (url, options) => {
    requests.push({ url, method: options.method, token: options.headers['X-CSRF-Token'], body: options.body });
    return Promise.resolve(new Response(null, { status: 204 }));
  });
  application = Application.start();
  application.register('dropdown', DropdownController);
  application.register('model-picker', ModelPickerController);
});

afterEach(() => {
  vi.unstubAllGlobals();
  application.stop();
  document.head.innerHTML = '';
  document.body.innerHTML = '';
});

describe('model picker', () => {
  it('opens on the chosen model', async () => {
    const { button, menu, options } = await render();

    button.click();

    expect(menu.hidden).toBe(false);
    expect(document.activeElement).toBe(options.openai);
  });

  it('sends the next message with the model picked, and closes', async () => {
    const { input, button, label, logo, menu, options } = await render();

    button.click();
    options.deepseek.click();

    expect(input.value).toBe('deepseek');
    expect(label.textContent).toBe('DeepSeek');
    expect(logo.querySelector('svg').dataset.name).toBe('deepseek');
    expect(options.deepseek.getAttribute('aria-checked')).toBe('true');
    expect(options.openai.getAttribute('aria-checked')).toBe('false');
    expect(menu.hidden).toBe(true);
  });

  it('logs a pick the server refused', async () => {
    vi.stubGlobal('fetch', () => Promise.resolve(new Response('{"message":"invalid"}', { status: 422 })));
    const log = vi.spyOn(console, 'error').mockImplementation(() => {});
    const { button, options } = await render();

    button.click();
    options.deepseek.click();

    await vi.waitFor(() =>
      expect(log).toHaveBeenCalledWith('Couldn\'t keep the model pick "deepseek": 422', '{"message":"invalid"}'),
    );
    log.mockRestore();
  });

  it('logs a pick that never reached the server', async () => {
    const failure = new TypeError('Failed to fetch');
    vi.stubGlobal('fetch', () => Promise.reject(failure));
    const log = vi.spyOn(console, 'error').mockImplementation(() => {});
    const { button, options } = await render();

    button.click();
    options.deepseek.click();

    await vi.waitFor(() => expect(log).toHaveBeenCalledWith('Couldn\'t keep the model pick "deepseek"', failure));
    log.mockRestore();
  });

  it('keeps a new pick for the chat right away', async () => {
    const { button, options } = await render();

    button.click();
    options.openai.click();
    button.click();
    options.deepseek.click();

    expect(requests).toEqual([
      { url: '/chats/1/model', method: 'PUT', token: 'token', body: '{"provider":"deepseek"}' },
    ]);
  });

  it('offers web search only with the models that can search', async () => {
    const { button, web, options } = await render();

    button.click();
    options.deepseek.click();
    expect(web.disabled).toBe(true);

    button.click();
    options.anthropic.click();
    expect(web.disabled).toBe(false);
  });

  it('moves between the models with a key, skipping those without one', async () => {
    const { button, menu, options } = await render();

    button.click();
    press(menu, 'ArrowDown');
    expect(document.activeElement).toBe(options.deepseek);

    press(menu, 'ArrowDown');
    expect(document.activeElement).toBe(options.anthropic);

    press(menu, 'ArrowUp');
    expect(document.activeElement).toBe(options.deepseek);

    press(menu, 'Home');
    expect(document.activeElement).toBe(options.anthropic);
  });
});
