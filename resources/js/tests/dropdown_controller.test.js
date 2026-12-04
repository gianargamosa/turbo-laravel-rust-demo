import { Application } from '@hotwired/stimulus';
import { afterEach, beforeEach, describe, expect, it } from 'vite-plus/test';

import DropdownController from '../controllers/dropdown_controller';

let application;

async function render() {
    document.body.innerHTML = `
        <div data-controller="dropdown">
            <button type="button" aria-expanded="false" data-dropdown-target="button" data-action="dropdown#toggle">Ada</button>
            <div hidden data-dropdown-target="menu"><a href="/settings">Settings</a></div>
        </div>
        <p id="elsewhere">Elsewhere</p>
    `;

    await new Promise((resolve) => setTimeout(resolve));

    return {
        button: document.querySelector('button'),
        menu: document.querySelector('[data-dropdown-target="menu"]'),
    };
}

beforeEach(() => {
    application = Application.start();
    application.register('dropdown', DropdownController);
});

afterEach(() => {
    application.stop();
    document.body.innerHTML = '';
});

describe('dropdown', () => {
    it('opens and closes from its button', async () => {
        const { button, menu } = await render();

        button.click();
        expect(menu.hidden).toBe(false);
        expect(button.getAttribute('aria-expanded')).toBe('true');

        button.click();
        expect(menu.hidden).toBe(true);
        expect(button.getAttribute('aria-expanded')).toBe('false');
    });

    it('closes on a click elsewhere', async () => {
        const { button, menu } = await render();

        button.click();
        document.getElementById('elsewhere').click();

        expect(menu.hidden).toBe(true);
    });

    it('stays open for clicks inside it', async () => {
        const { button, menu } = await render();

        button.click();
        menu.dispatchEvent(new MouseEvent('click', { bubbles: true }));

        expect(menu.hidden).toBe(false);
    });

    it('closes on Escape and returns focus to its button', async () => {
        const { button, menu } = await render();

        button.click();
        document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));

        expect(menu.hidden).toBe(true);
        expect(document.activeElement).toBe(button);
    });
});
