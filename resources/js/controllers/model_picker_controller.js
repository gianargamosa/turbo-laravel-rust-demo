import { Controller } from '@hotwired/stimulus';

// Picks the model a chat's next message is sent with, from a menu the dropdown controller opens.
// Arrow keys, Home, and End move between the models the app has a key for. Web search is offered
// only with the models that can search.
export default class extends Controller {
  static targets = ['input', 'label', 'logo', 'option', 'web'];

  choose({ currentTarget, params: { provider, label, web } }) {
    this.inputTarget.value = provider;
    this.labelTarget.textContent = label;
    if (this.hasLogoTarget) {
      this.logoTarget.innerHTML = currentTarget.querySelector('[data-logo]')?.innerHTML ?? '';
    }
    if (this.hasWebTarget) this.webTarget.disabled = !web;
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
