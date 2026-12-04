import { Application } from '@hotwired/stimulus';
import { config } from '@hotwired/turbo';
import { afterEach, beforeEach, describe, expect, it } from 'vite-plus/test';

import ConfirmController from '../controllers/confirm_controller';

let application;

beforeEach(async () => {
    document.body.innerHTML = `
        <form data-turbo-confirm="It can't be undone." data-confirm-title="Delete chat?" data-confirm-button="Delete chat"></form>
        <form id="plain" data-turbo-confirm="Sure?"></form>
        <dialog data-controller="confirm" data-action="click->confirm#closeOnBackdrop">
            <h2 data-confirm-target="title"></h2>
            <p data-confirm-target="message"></p>
            <button type="button" id="cancel" data-action="confirm#cancel">Cancel</button>
            <button type="button" data-confirm-target="button" data-action="confirm#accept"></button>
        </dialog>
    `;
    application = Application.start();
    application.register('confirm', ConfirmController);
    await Promise.resolve();
});

afterEach(() => {
    application.stop();
});

const dialog = () => document.querySelector('dialog');
const ask = (form = document.querySelector('form')) => config.forms.confirm(form.dataset.turboConfirm, form);

describe('confirm controller', () => {
    it('asks in the dialog, with the form’s wording', () => {
        ask();

        expect(dialog().open).toBe(true);
        expect(dialog().querySelector('h2').textContent).toBe('Delete chat?');
        expect(dialog().querySelector('p').textContent).toBe("It can't be undone.");
        expect(dialog().querySelector('[data-confirm-target="button"]').textContent).toBe('Delete chat');
    });

    it('falls back to general wording', () => {
        ask(document.querySelector('#plain'));

        expect(dialog().querySelector('h2').textContent).toBe('Are you sure?');
        expect(dialog().querySelector('[data-confirm-target="button"]').textContent).toBe('Confirm');
    });

    it('submits when confirmed', async () => {
        const answer = ask();
        dialog().querySelector('[data-confirm-target="button"]').click();

        await expect(answer).resolves.toBe(true);
        expect(dialog().open).toBe(false);
    });

    it('doesn’t submit when cancelled, or when the backdrop is clicked', async () => {
        let answer = ask();
        document.querySelector('#cancel').click();
        await expect(answer).resolves.toBe(false);

        answer = ask();
        dialog().dispatchEvent(new MouseEvent('click', { bubbles: true }));
        await expect(answer).resolves.toBe(false);
    });

    it('goes back to the browser’s confirm when the dialog leaves the page', async () => {
        const answer = ask();
        dialog().remove();
        await Promise.resolve();

        await expect(answer).resolves.toBe(false);
        expect(config.forms.confirm).toBeUndefined();
    });
});
