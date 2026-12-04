import { Application } from '@hotwired/stimulus';
import { afterEach, beforeEach, describe, expect, it } from 'vite-plus/test';

import ProfileFormController from '../controllers/profile_form_controller';

let application;

const render = async ({ open = false } = {}) => {
  document.body.innerHTML = `
    <form data-controller="profile-form" data-action="submit->profile-form#submit"
          data-profile-form-email-value="ada@example.com" data-profile-form-open-value="${open}">
      <input name="email" value="ada@example.com" data-profile-form-target="email">
      <button type="submit" id="save">Save</button>
      <dialog data-profile-form-target="dialog" data-action="close->profile-form#closed click->profile-form#closeOnBackdrop">
        <input name="password" type="password" disabled data-profile-form-target="password">
        <button type="button" id="cancel" data-action="profile-form#cancel">Cancel</button>
      </dialog>
    </form>
  `;
  application = Application.start();
  application.register('profile-form', ProfileFormController);
  await Promise.resolve();
};

afterEach(() => {
  application.stop();
});

const form = () => document.querySelector('form');
const dialog = () => document.querySelector('dialog');
const password = () => document.querySelector('[name="password"]');
const email = () => document.querySelector('[name="email"]');
const submit = () => {
  const event = new Event('submit', { bubbles: true, cancelable: true });
  form().dispatchEvent(event);
  return event;
};

describe('profile form controller', () => {
  beforeEach(() => render());

  it('saves a name change without asking for the password', () => {
    expect(submit().defaultPrevented).toBe(false);
    expect(dialog().open).toBe(false);
    expect(password().disabled).toBe(true);
  });

  it('asks for the password before saving a new email', () => {
    email().value = 'new@example.com';

    expect(submit().defaultPrevented).toBe(true);
    expect(dialog().open).toBe(true);
    expect(password().disabled).toBe(false);
  });

  it('submits once the dialog is open', () => {
    email().value = 'new@example.com';
    submit();

    expect(submit().defaultPrevented).toBe(false);
  });

  it('ignores a change of case', () => {
    email().value = ' ADA@example.com ';

    expect(submit().defaultPrevented).toBe(false);
  });

  it('clears and disables the password when cancelled', () => {
    email().value = 'new@example.com';
    submit();
    password().value = 'secret';
    document.querySelector('#cancel').click();
    dialog().dispatchEvent(new Event('close'));

    expect(dialog().open).toBe(false);
    expect(password().value).toBe('');
    expect(password().disabled).toBe(true);
  });
});

describe('after a wrong password', () => {
  beforeEach(() => render({ open: true }));

  it('opens the dialog again', () => {
    expect(dialog().open).toBe(true);
    expect(password().disabled).toBe(false);
  });
});
