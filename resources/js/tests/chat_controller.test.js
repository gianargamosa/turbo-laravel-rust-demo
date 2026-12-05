import { Application } from '@hotwired/stimulus';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';

import ChatController from '../controllers/chat_controller';

let application;

const tick = () => new Promise((resolve) => setTimeout(resolve));

async function render(message = '') {
  document.body.innerHTML = `
        <main data-controller="chat">
            <span hidden data-chat-target="status">Generating</span>
            <div id="messages" data-chat-target="messages" data-action="scroll->chat#track"></div>
            <button type="button" hidden data-chat-target="scrollDown" data-action="chat#scrollDown">Scroll down</button>
            <form>
                <textarea data-chat-target="input" data-action="keydown->chat#submitOnEnter input->chat#change">${message}</textarea>
                <button type="submit" data-chat-target="submit">Send</button>
            </form>
        </main>
    `;

  await tick();

  const form = document.querySelector('form');
  const requestSubmit = vi.fn();
  form.requestSubmit = requestSubmit;

  return {
    messages: document.getElementById('messages'),
    input: document.querySelector('textarea'),
    status: document.querySelector('[data-chat-target="status"]'),
    scrollDown: document.querySelector('[data-chat-target="scrollDown"]'),
    submit: document.querySelector('[data-chat-target="submit"]'),
    requestSubmit,
  };
}

function scroll(element, top) {
  element.scrollTop = top;
  element.dispatchEvent(new Event('scroll'));
}

function press(input, options = {}) {
  const event = new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true, ...options });
  input.dispatchEvent(event);

  return event;
}

beforeEach(() => {
  application = Application.start();
  application.register('chat', ChatController);
});

afterEach(() => {
  application.stop();
  document.body.innerHTML = '';
});

describe('chat', () => {
  it('sends the message on Enter', async () => {
    const { input, requestSubmit } = await render('What are the newest posts?');

    expect(press(input).defaultPrevented).toBe(true);
    expect(requestSubmit).toHaveBeenCalledOnce();
  });

  it('adds a line on Shift+Enter', async () => {
    const { input, requestSubmit } = await render('First line');

    expect(press(input, { shiftKey: true }).defaultPrevented).toBe(false);
    expect(requestSubmit).not.toHaveBeenCalled();
  });

  it('does not send an empty message', async () => {
    const { input, requestSubmit } = await render('   ');

    expect(press(input).defaultPrevented).toBe(true);
    expect(requestSubmit).not.toHaveBeenCalled();
  });

  it('leaves other keys alone', async () => {
    const { input, requestSubmit } = await render('Hi');

    expect(press(input, { key: 'a' }).defaultPrevented).toBe(false);
    expect(requestSubmit).not.toHaveBeenCalled();
  });

  it('focuses each new message box', async () => {
    const { input } = await render();

    expect(document.activeElement).toBe(input);

    const replacement = document.createElement('textarea');
    replacement.dataset.chatTarget = 'input';
    input.replaceWith(replacement);
    await tick();

    expect(document.activeElement).toBe(replacement);
  });

  it('scrolls to the newest message as replies stream in', async () => {
    const { messages } = await render();
    Object.defineProperty(messages, 'scrollHeight', { configurable: true, value: 640 });

    messages.insertAdjacentHTML('beforeend', '<p id="message_1_content"></p>');
    await tick();

    expect(messages.scrollTop).toBe(640);
  });

  it('stops following replies when scrolled up, and offers to scroll back down', async () => {
    const { messages, scrollDown } = await render();
    Object.defineProperty(messages, 'scrollHeight', { configurable: true, value: 1000 });
    Object.defineProperty(messages, 'clientHeight', { configurable: true, value: 400 });
    const scrollTo = vi.fn();
    messages.scrollTo = scrollTo;
    scroll(messages, 600);

    scroll(messages, 200);
    expect(scrollDown.hidden).toBe(false);

    Object.defineProperty(messages, 'scrollHeight', { configurable: true, value: 1200 });
    messages.insertAdjacentHTML('beforeend', '<p>More of the reply</p>');
    await tick();
    expect(messages.scrollTop).toBe(200);

    scrollDown.click();
    expect(scrollTo).toHaveBeenCalledWith({ top: 1200, behavior: 'smooth' });
    expect(scrollDown.hidden).toBe(true);
  });

  it('hides the button again at the bottom', async () => {
    const { messages, scrollDown } = await render();
    Object.defineProperty(messages, 'scrollHeight', { configurable: true, value: 1000 });
    Object.defineProperty(messages, 'clientHeight', { configurable: true, value: 400 });
    scroll(messages, 600);
    scroll(messages, 100);

    scroll(messages, 580);

    expect(scrollDown.hidden).toBe(true);
  });

  it('shows the status while a reply streams in', async () => {
    const { messages, status } = await render();

    messages.innerHTML =
      '<div id="message_2"><turbo-stream-source src="/chat/messages/2/reply"></turbo-stream-source></div>';
    await tick();

    expect(status.hidden).toBe(false);

    messages.innerHTML = '<div id="message_2"><p>Done.</p></div>';
    await tick();

    expect(status.hidden).toBe(true);
  });

  it('sends a suggested question', async () => {
    const { messages, input, submit, requestSubmit } = await render();
    messages.innerHTML = `<button type="button" data-action="chat#ask" data-chat-question-param="Summarize “Hello”">Summarize “Hello”</button>`;
    await tick();

    messages.querySelector('button').click();

    expect(input.value).toBe('Summarize “Hello”');
    expect(submit.disabled).toBe(false);
    expect(requestSubmit).toHaveBeenCalledOnce();
  });

  it('only enables Send when there is something to send', async () => {
    const { input, submit } = await render();

    expect(submit.disabled).toBe(true);

    input.value = 'Hello';
    input.dispatchEvent(new Event('input'));
    expect(submit.disabled).toBe(false);

    input.value = '   ';
    input.dispatchEvent(new Event('input'));
    expect(submit.disabled).toBe(true);
  });
});

describe('chat controller files', () => {
  async function renderWithFiles() {
    document.body.innerHTML = `
            <main data-controller="chat">
                <div data-chat-target="messages"></div>
                <form>
                    <input type="file" multiple hidden data-chat-target="picker" data-action="change->chat#attach">
                    <ul data-chat-target="files"></ul>
                    <template data-chat-target="chip">
                        <li><img data-preview hidden alt=""><span data-icon>icon</span><span data-name></span><button type="button" data-action="chat#remove" data-label="Remove %{name}">x</button></li>
                    </template>
                    <textarea data-chat-target="input" data-action="keydown->chat#submitOnEnter input->chat#change"></textarea>
                    <button type="button" data-action="chat#browse">Attach</button>
                    <button type="submit" data-chat-target="submit">Send</button>
                </form>
            </main>
        `;
    await tick();

    return {
      picker: document.querySelector('input[type="file"]'),
      submit: document.querySelector('[data-chat-target="submit"]'),
      chips: () => Array.from(document.querySelectorAll('[data-chat-target="files"] li')),
    };
  }

  function choose(picker, ...files) {
    const list = new DataTransfer();
    files.forEach((file) => list.items.add(file));
    picker.files = list.files;
    picker.dispatchEvent(new Event('change', { bubbles: true }));
  }

  it('opens the file picker from the attach button', async () => {
    const { picker } = await renderWithFiles();
    const click = vi.spyOn(picker, 'click');

    document.querySelector('[data-action="chat#browse"]').click();

    expect(click).toHaveBeenCalled();
  });

  it('lists the chosen files and lets a message be only files', async () => {
    const { picker, submit, chips } = await renderWithFiles();
    expect(submit.disabled).toBe(true);

    choose(picker, new File(['a'], 'notes.md', { type: 'text/markdown' }), new File(['b'], '<b>x</b>.txt'));

    expect(chips().map((chip) => chip.querySelector('[data-name]').textContent)).toEqual(['notes.md', '<b>x</b>.txt']);
    expect(chips()[1].querySelector('b')).toBeNull();
    expect(chips()[0].querySelector('button').getAttribute('aria-label')).toBe('Remove notes.md');
    expect(submit.disabled).toBe(false);
  });

  it('removes one file and keeps the rest', async () => {
    const { picker, submit, chips } = await renderWithFiles();
    choose(picker, new File(['a'], 'a.txt'), new File(['b'], 'b.txt'));
    await tick();

    chips()[0].querySelector('button').click();
    await tick();

    expect(Array.from(picker.files, (file) => file.name)).toEqual(['b.txt']);
    expect(chips()).toHaveLength(1);

    chips()[0].querySelector('button').click();
    await tick();

    expect(picker.files).toHaveLength(0);
    expect(chips()).toHaveLength(0);
    expect(submit.disabled).toBe(true);
  });
});
