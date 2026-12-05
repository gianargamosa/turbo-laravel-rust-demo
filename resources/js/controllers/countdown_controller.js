import { Controller } from '@hotwired/stimulus';

// Keeps a button disabled until a wait is over, counting down the seconds on it, such as the wait
// before another one-time password can be sent. `waiting` holds `%{seconds}` for the count.
export default class extends Controller {
  static targets = ['button'];
  static values = { seconds: Number, waiting: String, ready: String };

  connect() {
    this.remaining = this.secondsValue;
    this.render();

    if (this.remaining > 0) {
      this.timer = setInterval(() => this.tick(), 1000);
    }
  }

  disconnect() {
    clearInterval(this.timer);
  }

  tick() {
    this.remaining -= 1;

    if (this.remaining <= 0) {
      clearInterval(this.timer);
    }

    this.render();
  }

  render() {
    const waiting = this.remaining > 0;

    this.buttonTarget.disabled = waiting;
    this.buttonTarget.textContent = waiting
      ? this.waitingValue.replace('%{seconds}', String(this.remaining))
      : this.readyValue;
  }
}
