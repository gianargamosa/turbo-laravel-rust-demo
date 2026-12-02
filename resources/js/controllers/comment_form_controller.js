import { Controller } from '@hotwired/stimulus';

// Grows the comment box with its text, counts characters against the limit the server
// validates, and submits on Ctrl+Enter or Cmd+Enter.
export default class extends Controller {
    static targets = ['input', 'count'];
    static values = { max: Number };

    connect() {
        this.update();
    }

    update() {
        const { length } = this.inputTarget.value;

        this.inputTarget.style.height = 'auto';
        this.inputTarget.style.height = `${this.inputTarget.scrollHeight}px`;

        if (this.hasCountTarget) {
            this.countTarget.textContent = `${length} / ${this.maxValue}`;
            this.countTarget.classList.toggle('text-red-600', length > this.maxValue);
        }
    }

    submitOnShortcut(event) {
        if (event.key === 'Enter' && (event.ctrlKey || event.metaKey)) {
            event.preventDefault();
            this.element.requestSubmit();
        }
    }
}
