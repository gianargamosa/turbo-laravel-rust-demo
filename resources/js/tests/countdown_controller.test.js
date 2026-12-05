import { Application } from '@hotwired/stimulus';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';

import CountdownController from '../controllers/countdown_controller';

let application;

async function render(seconds) {
  document.body.innerHTML = `
        <form data-controller="countdown" data-countdown-seconds-value="${seconds}"
              data-countdown-waiting-value="Resend code in %{seconds}s" data-countdown-ready-value="Resend code">
            <button type="submit" data-countdown-target="button">Resend code</button>
        </form>
    `;

  await vi.advanceTimersByTimeAsync(0);

  return document.querySelector('button');
}

beforeEach(() => {
  vi.useFakeTimers();
  application = Application.start();
  application.register('countdown', CountdownController);
});

afterEach(() => {
  application.stop();
  document.body.innerHTML = '';
  vi.useRealTimers();
});

describe('countdown', () => {
  it('counts down, then enables the button', async () => {
    const button = await render(60);

    expect(button.disabled).toBe(true);
    expect(button.textContent).toBe('Resend code in 60s');

    await vi.advanceTimersByTimeAsync(1000);
    expect(button.textContent).toBe('Resend code in 59s');

    await vi.advanceTimersByTimeAsync(59000);
    expect(button.disabled).toBe(false);
    expect(button.textContent).toBe('Resend code');
  });

  it('is ready at once when there is nothing to wait for', async () => {
    const button = await render(0);

    expect(button.disabled).toBe(false);
    expect(button.textContent).toBe('Resend code');
  });
});
