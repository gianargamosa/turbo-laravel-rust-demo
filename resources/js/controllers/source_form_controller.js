import { Controller } from '@hotwired/stimulus';

// Shows only the fields for the kind of source chosen, and disables the others so they aren't
// submitted. Without JavaScript every field shows, and the server reads the ones the kind needs.
export default class extends Controller {
    static targets = ['fields'];

    connect() {
        this.choose();
    }

    choose() {
        const kind = this.element.querySelector('input[name="kind"]:checked')?.value;

        for (const fields of this.fieldsTargets) {
            const chosen = fields.dataset.kind === kind;

            fields.hidden = !chosen;
            fields.disabled = !chosen;
        }
    }
}
