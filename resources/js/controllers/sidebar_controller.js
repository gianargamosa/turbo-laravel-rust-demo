import { Controller } from '@hotwired/stimulus';

const STORAGE_KEY = 'sidebar:collapsed';

// Hides and shows the app shell's sidebar, and remembers the choice across pages and visits.
export default class extends Controller {
    static targets = ['panel', 'opener'];

    connect() {
        this.render(localStorage.getItem(STORAGE_KEY) === 'true');
    }

    openerTargetConnected() {
        this.render(localStorage.getItem(STORAGE_KEY) === 'true');
    }

    collapse() {
        localStorage.setItem(STORAGE_KEY, 'true');
        this.render(true);
    }

    expand() {
        localStorage.setItem(STORAGE_KEY, 'false');
        this.render(false);
    }

    render(collapsed) {
        if (this.hasPanelTarget) {
            this.panelTarget.hidden = collapsed;
        }

        this.openerTargets.forEach((opener) => (opener.hidden = !collapsed));
        this.element.classList.toggle('md:pl-2', collapsed);
    }
}
