import { Controller } from '@hotwired/stimulus';
import { put } from '@rails/request.js';

// Picks the model a chat's next message is sent with, from a menu the dropdown controller opens.
// Arrow keys, Home, and End move between the models the app has a key for. Web search is offered
// only with the models that can search. The chat keeps the pick right away, so it's still chosen
// after leaving the page without sending.
export default class extends Controller {
  static targets = ['input', 'label', 'logo', 'option', 'web'];
  static values = { url: String };

  choose({ currentTarget, params: { provider, label, web } }) {
    if (provider !== this.inputTarget.value) this.save(provider);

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

  // Request.JS resolves on error statuses too, so `.catch` alone would only log failed requests.
  save(provider) {
    if (!this.urlValue) return;

    put(this.urlValue, { body: { provider }, responseKind: 'json' })
      .then(async (response) => {
        if (!response.ok) {
          console.error(`Couldn't keep the model pick "${provider}": ${response.statusCode}`, await response.text);
        }
      })
      .catch((error) => console.error(`Couldn't keep the model pick "${provider}"`, error));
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
