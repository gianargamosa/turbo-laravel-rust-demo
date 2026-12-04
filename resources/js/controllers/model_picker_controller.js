import { Controller } from '@hotwired/stimulus';

// Picks the model a chat's next message is sent with, from a menu the dropdown controller opens.
// Arrow keys, Home, and End move between the models the app has a key for.
export default class extends Controller {
    static targets = ['input', 'label', 'option'];

    choose({ params: { provider, label } }) {
        this.inputTarget.value = provider;
        this.labelTarget.textContent = label;
        this.optionTargets.forEach((option) => {
            option.setAttribute('aria-checked', String(option.dataset.modelPickerProviderParam === provider));
        });
    }

    // Runs after the dropdown toggles, so it only moves focus when the menu just opened.
    focusChosen({ currentTarget }) {
        if (currentTarget.getAttribute('aria-expanded') !== 'true') return;

        const chosen = this.enabledOptions().find((option) => option.getAttribute('aria-checked') === 'true');
        (chosen ?? this.enabledOptions()[0])?.focus();
    }

    navigate(event) {
        const options = this.enabledOptions();
        const index = options.indexOf(document.activeElement);
        const next = {
            ArrowDown: options[(index + 1) % options.length],
            ArrowUp: options[(index - 1 + options.length) % options.length],
            Home: options[0],
            End: options[options.length - 1],
        }[event.key];

        if (next) {
            event.preventDefault();
            next.focus();
        }
    }

    enabledOptions() {
        return this.optionTargets.filter((option) => !option.disabled);
    }
}
