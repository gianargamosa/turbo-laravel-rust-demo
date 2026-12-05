import { Controller } from '@hotwired/stimulus';

// A one-time password typed one digit per box. Typing moves to the next box, Backspace on an empty
// box goes back, and pasting or autofilling the code fills every box. The digits go to the form in
// one hidden field, which is sent as soon as every box is filled.
export default class extends Controller {
  static targets = ['digit', 'value'];

  // A box may receive several characters at once, such as an autofilled code, so they're spread
  // over the boxes from this one on.
  type({ target }) {
    const digits = target.value.replace(/\D/g, '');
    target.value = '';

    this.fill(this.digitTargets.indexOf(target), digits);
  }

  paste(event) {
    event.preventDefault();

    const digits = (event.clipboardData?.getData('text') ?? '').replace(/\D/g, '');
    const start = digits.length >= this.digitTargets.length ? 0 : this.digitTargets.indexOf(event.target);

    this.fill(start, digits);
  }

  navigate(event) {
    const index = this.digitTargets.indexOf(event.target);
    const previous = this.digitTargets[index - 1];
    const next = this.digitTargets[index + 1];

    if (event.key === 'Backspace' && event.target.value === '' && previous) {
      event.preventDefault();
      previous.value = '';
      previous.focus();
      this.update();
    } else if (event.key === 'ArrowLeft' && previous) {
      event.preventDefault();
      previous.focus();
    } else if (event.key === 'ArrowRight' && next) {
      event.preventDefault();
      next.focus();
    }
  }

  select({ target }) {
    target.select();
  }

  fill(start, digits) {
    const boxes = this.digitTargets.slice(start, start + digits.length);
    boxes.forEach((box, offset) => {
      box.value = digits[offset];
    });

    const after = this.digitTargets[start + boxes.length] ?? this.digitTargets[this.digitTargets.length - 1];
    after.focus();

    this.update();
  }

  update() {
    this.valueTarget.value = this.digitTargets.map((box) => box.value).join('');

    if (this.valueTarget.value.length === this.digitTargets.length && !this.submitted) {
      this.submitted = true;
      this.element.closest('form')?.requestSubmit();
    }
  }
}
