import { Controller } from '@hotwired/stimulus';
import { config } from '@hotwired/turbo';

// Asks before a form with data-turbo-confirm submits, in this dialog instead of the browser's
// confirm(). The form's data-confirm-title and data-confirm-button set the heading and button.
export default class extends Controller {
    static targets = ['title', 'message', 'button'];

    connect() {
        config.forms.confirm = (message, form) => this.ask(message, form);
    }

    disconnect() {
        config.forms.confirm = undefined;
        this.cancel();
    }

    ask(message, form) {
        this.titleTarget.textContent = form.dataset.confirmTitle ?? 'Are you sure?';
        this.messageTarget.textContent = message;
        this.buttonTarget.textContent = form.dataset.confirmButton ?? 'Confirm';
        this.element.returnValue = '';
        this.element.showModal();

        return new Promise((resolve) => {
            this.element.addEventListener('close', () => resolve(this.element.returnValue === 'confirm'), {
                once: true,
            });
        });
    }

    accept() {
        this.element.close('confirm');
    }

    cancel() {
        if (this.element.open) {
            this.element.close();
        }
    }

    // A click on the backdrop lands on the dialog itself, outside its content.
    closeOnBackdrop(event) {
        if (event.target === this.element) {
            this.cancel();
        }
    }
}
