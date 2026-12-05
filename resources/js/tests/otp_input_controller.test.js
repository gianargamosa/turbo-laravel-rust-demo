import { Application } from '@hotwired/stimulus';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';

import OtpInputController from '../controllers/otp_input_controller';

let application;

const tick = () => new Promise((resolve) => setTimeout(resolve));

async function render() {
  const boxes = Array.from(
    { length: 6 },
    () =>
      '<input type="text" data-otp-input-target="digit" data-action="input->otp-input#type keydown->otp-input#navigate paste->otp-input#paste focus->otp-input#select">',
  ).join('');

  document.body.innerHTML = `
        <form>
            <div data-controller="otp-input">
                <input type="hidden" name="one_time_password" data-otp-input-target="value">
                ${boxes}
            </div>
        </form>
    `;

  await tick();

  const requestSubmit = vi.fn();
  document.querySelector('form').requestSubmit = requestSubmit;

  return {
    boxes: Array.from(document.querySelectorAll('[data-otp-input-target="digit"]')),
    value: document.querySelector('[name="one_time_password"]'),
    requestSubmit,
  };
}

function type(box, text) {
  box.value = text;
  box.dispatchEvent(new Event('input', { bubbles: true }));
}

function press(box, key) {
  const event = new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true });
  box.dispatchEvent(event);

  return event;
}

function paste(box, text) {
  const event = new Event('paste', { bubbles: true, cancelable: true });
  event.clipboardData = { getData: () => text };
  box.dispatchEvent(event);
}

beforeEach(() => {
  application = Application.start();
  application.register('otp-input', OtpInputController);
});

afterEach(() => {
  application.stop();
  document.body.innerHTML = '';
});

describe('otp input', () => {
  it('moves to the next box as each digit is typed', async () => {
    const { boxes, value } = await render();

    type(boxes[0], '4');

    expect(boxes[0].value).toBe('4');
    expect(document.activeElement).toBe(boxes[1]);
    expect(value.value).toBe('4');
  });

  it('ignores anything but digits', async () => {
    const { boxes, value } = await render();

    type(boxes[0], 'a');

    expect(boxes[0].value).toBe('');
    expect(value.value).toBe('');
  });

  it('goes back and clears the previous box on Backspace in an empty one', async () => {
    const { boxes, value } = await render();
    type(boxes[0], '4');
    type(boxes[1], '2');

    expect(press(boxes[2], 'Backspace').defaultPrevented).toBe(true);

    expect(boxes[1].value).toBe('');
    expect(document.activeElement).toBe(boxes[1]);
    expect(value.value).toBe('4');
  });

  it('fills every box from a pasted code, and sends it', async () => {
    const { boxes, value, requestSubmit } = await render();

    paste(boxes[2], '123 456');

    expect(boxes.map((box) => box.value)).toEqual(['1', '2', '3', '4', '5', '6']);
    expect(value.value).toBe('123456');
    expect(requestSubmit).toHaveBeenCalledOnce();
  });

  it('spreads an autofilled code over the boxes', async () => {
    const { boxes, value, requestSubmit } = await render();

    type(boxes[0], '654321');

    expect(value.value).toBe('654321');
    expect(requestSubmit).toHaveBeenCalledOnce();
  });

  it('waits for every digit before sending', async () => {
    const { boxes, requestSubmit } = await render();

    '12345'.split('').forEach((digit, index) => type(boxes[index], digit));

    expect(requestSubmit).not.toHaveBeenCalled();
  });

  it('moves between boxes with the arrow keys', async () => {
    const { boxes } = await render();
    boxes[2].focus();

    press(boxes[2], 'ArrowLeft');
    expect(document.activeElement).toBe(boxes[1]);

    press(boxes[1], 'ArrowRight');
    expect(document.activeElement).toBe(boxes[2]);
  });
});
