import { Controller } from '@hotwired/stimulus';

// Asks for the current password in a dialog before the profile form saves a new email address.
export default class extends Controller {
  static targets = ['email', 'dialog', 'password'];
  static values = { email: String, open: Boolean };

  connect() {
    if (this.openValue) {
      this.ask();
    }
  }

  submit(event) {
    if (this.emailChanged && !this.dialogTarget.open) {
      event.preventDefault();
      this.ask();
    }
  }

  ask() {
    this.passwordTarget.disabled = false;
    this.dialogTarget.showModal();
    this.passwordTarget.focus();
  }

  cancel() {
    this.dialogTarget.close();
  }

  // The password only goes with the form while the dialog asks for it.
  closed() {
    this.passwordTarget.value = '';
    this.passwordTarget.disabled = true;
  }

  // A click on the backdrop lands on the dialog itself, outside its content.
  closeOnBackdrop(event) {
    if (event.target === this.dialogTarget) {
      this.cancel();
    }
  }

  get emailChanged() {
    return this.emailTarget.value.trim().toLowerCase() !== this.emailValue.toLowerCase();
  }
}
