import { Application } from '@hotwired/stimulus';
import { afterEach, beforeEach, describe, expect, it } from 'vite-plus/test';

import SidebarController from '../controllers/sidebar_controller';

let application;

async function render() {
    document.body.innerHTML = `
        <div data-controller="sidebar">
            <aside data-sidebar-target="panel">
                <button id="collapse" data-action="sidebar#collapse">Hide</button>
            </aside>
            <main>
                <button id="expand" hidden data-sidebar-target="opener" data-action="sidebar#expand">Show</button>
            </main>
        </div>
    `;

    await new Promise((resolve) => setTimeout(resolve));

    return {
        panel: document.querySelector('aside'),
        opener: document.getElementById('expand'),
    };
}

beforeEach(() => {
    localStorage.clear();
    application = Application.start();
    application.register('sidebar', SidebarController);
});

afterEach(() => {
    application.stop();
    document.body.innerHTML = '';
});

describe('sidebar', () => {
    it('starts open', async () => {
        const { panel, opener } = await render();

        expect(panel.hidden).toBe(false);
        expect(opener.hidden).toBe(true);
    });

    it('collapses and expands', async () => {
        const { panel, opener } = await render();

        document.getElementById('collapse').click();
        expect(panel.hidden).toBe(true);
        expect(opener.hidden).toBe(false);

        opener.click();
        expect(panel.hidden).toBe(false);
        expect(opener.hidden).toBe(true);
    });

    it('remembers being collapsed on the next page', async () => {
        await render();
        document.getElementById('collapse').click();

        const { panel, opener } = await render();

        expect(panel.hidden).toBe(true);
        expect(opener.hidden).toBe(false);
    });
});
