import { Application } from '@hotwired/stimulus';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';

import FlashController from '../controllers/flash_controller';

let application;

async function render(delay = 1000) {
    document.body.innerHTML = `
        <div id="flash">
            <div data-controller="flash" data-flash-delay-value="${delay}"
                 data-action="mouseenter->flash#pause mouseleave->flash#resume">
                <p>Post deleted.</p>
                <button type="button" data-action="flash#dismiss">Dismiss</button>
            </div>
        </div>
    `;

    await vi.advanceTimersByTimeAsync(0);

    return document.querySelector('[data-controller="flash"]');
}

const toasts = () => document.querySelectorAll('[data-controller="flash"]').length;

beforeEach(() => {
    vi.useFakeTimers();
    application = Application.start();
    application.register('flash', FlashController);
});

afterEach(() => {
    application.stop();
    document.body.innerHTML = '';
    vi.useRealTimers();
});

describe('flash', () => {
    it('dismisses itself after the delay', async () => {
        await render(1000);

        await vi.advanceTimersByTimeAsync(999);
        expect(toasts()).toBe(1);

        await vi.advanceTimersByTimeAsync(1 + 200);
        expect(toasts()).toBe(0);
    });

    it('fades out before it goes', async () => {
        const toast = await render(1000);

        await vi.advanceTimersByTimeAsync(1000);

        expect(toast.classList.contains('opacity-0')).toBe(true);
        expect(toasts()).toBe(1);
    });

    it('closes from its button', async () => {
        await render(60_000);

        document.querySelector('button').click();
        await vi.advanceTimersByTimeAsync(200);

        expect(toasts()).toBe(0);
    });

    it('stays open while hovered', async () => {
        const toast = await render(1000);

        toast.dispatchEvent(new MouseEvent('mouseenter'));
        await vi.advanceTimersByTimeAsync(5000);
        expect(toasts()).toBe(1);

        toast.dispatchEvent(new MouseEvent('mouseleave'));
        await vi.advanceTimersByTimeAsync(1200);
        expect(toasts()).toBe(0);
    });
});
