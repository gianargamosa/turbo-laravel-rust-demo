import { Application } from '@hotwired/stimulus';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';

import CommentFormController from '../controllers/comment_form_controller';

let application;

async function render(body = '') {
    document.body.innerHTML = `
        <form data-controller="comment-form" data-comment-form-max-value="10">
            <textarea
                data-comment-form-target="input"
                data-action="input->comment-form#update keydown->comment-form#submitOnShortcut"
            >${body}</textarea>
            <span data-comment-form-target="count"></span>
        </form>
    `;

    await new Promise((resolve) => setTimeout(resolve));

    return {
        form: document.querySelector('form'),
        input: document.querySelector('textarea'),
        count: document.querySelector('span'),
    };
}

function type(input, value) {
    input.value = value;
    input.dispatchEvent(new Event('input'));
}

function press(input, options) {
    const event = new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true, ...options });
    input.dispatchEvent(event);

    return event;
}

beforeEach(async () => {
    application = Application.start();
    application.register('comment-form', CommentFormController);
});

afterEach(() => {
    application.stop();
    document.body.innerHTML = '';
});

describe('comment form', () => {
    it('counts characters against the limit', async () => {
        const { input, count } = await render('Hi');

        expect(count.textContent).toBe('2 / 10');

        type(input, 'Hello there');

        expect(count.textContent).toBe('11 / 10');
        expect(count.classList.contains('text-red-600')).toBe(true);

        type(input, 'Hello');

        expect(count.classList.contains('text-red-600')).toBe(false);
    });

    it('submits on Ctrl+Enter and Cmd+Enter', async () => {
        const { form, input } = await render('First!');
        const requestSubmit = vi.fn();
        form.requestSubmit = requestSubmit;

        expect(press(input, { ctrlKey: true }).defaultPrevented).toBe(true);
        press(input, { metaKey: true });

        expect(requestSubmit).toHaveBeenCalledTimes(2);
    });

    it('keeps plain Enter for new lines', async () => {
        const { form, input } = await render();
        const requestSubmit = vi.fn();
        form.requestSubmit = requestSubmit;

        expect(press(input, {}).defaultPrevented).toBe(false);
        expect(requestSubmit).not.toHaveBeenCalled();
    });

    it('connects to forms that Turbo Streams swap in', async () => {
        await render();
        const { count } = await render('Replaced');

        expect(count.textContent).toBe('8 / 10');
    });
});
