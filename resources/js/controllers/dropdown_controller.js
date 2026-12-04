import { Controller } from '@hotwired/stimulus';

// A menu that opens from its button, and closes on a click elsewhere or on Escape.
export default class extends Controller {
    static targets = ['button', 'menu'];

    connect() {
        this.closeOnOutsideClick = (event) => {
            if (!this.element.contains(event.target)) {
                this.close();
            }
        };
        this.closeOnEscape = (event) => {
            if (event.key === 'Escape') {
                this.close();
                this.buttonTarget.focus();
            }
        };

        document.addEventListener('click', this.closeOnOutsideClick);
        document.addEventListener('keydown', this.closeOnEscape);
    }

    disconnect() {
        document.removeEventListener('click', this.closeOnOutsideClick);
        document.removeEventListener('keydown', this.closeOnEscape);
    }

    toggle() {
        if (this.menuTarget.hidden) {
            this.open();
        } else {
            this.close();
        }
    }

    open() {
        this.menuTarget.hidden = false;
        this.buttonTarget.setAttribute('aria-expanded', 'true');
    }

    close() {
        this.menuTarget.hidden = true;
        this.buttonTarget.setAttribute('aria-expanded', 'false');
    }
}
