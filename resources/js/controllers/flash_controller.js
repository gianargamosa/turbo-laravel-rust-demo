import { Controller } from '@hotwired/stimulus';

// Dismisses a flash toast after a few seconds, or when its close button is clicked. Hovering keeps
// it open so it can be read.
export default class extends Controller {
    static values = { delay: { type: Number, default: 5000 } };

    connect() {
        this.resume();
    }

    disconnect() {
        this.pause();
    }

    pause() {
        clearTimeout(this.timeout);
    }

    resume() {
        this.pause();
        this.timeout = setTimeout(() => this.dismiss(), this.delayValue);
    }

    dismiss() {
        this.pause();
        this.element.classList.add('opacity-0', 'translate-x-2');
        setTimeout(() => this.element.remove(), 200);
    }
}
