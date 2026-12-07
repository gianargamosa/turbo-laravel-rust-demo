import { Controller } from '@hotwired/stimulus';

// The welcome page's dot terrain, with threats marked on it as it passes. Without WebGPU the
// canvas stays empty.
export default class extends Controller {
  connect() {
    this.connected = true;

    import('../welcome/terrain')
      .then(({ renderTerrain }) => renderTerrain(this.element, { threats: true }))
      .then((stop) => {
        if (this.connected) {
          this.stop = stop;
        } else {
          stop();
        }
      })
      .catch(() => undefined);
  }

  disconnect() {
    this.connected = false;
    this.stop?.();
    this.stop = undefined;
  }
}
