let dispose;

// Turbo swaps pages without reloading scripts, so the terrain starts on every visit to the page...
addEventListener('turbo:load', () => {
    const canvas = document.getElementById('terrain');

    if (!canvas) return;

    import('./welcome/terrain')
        .then(({ renderTerrain }) => renderTerrain(canvas))
        .then((stop) => {
            dispose = stop;
            document.getElementById('sky')?.remove();
        })
        .catch(() => undefined);
});

addEventListener('turbo:before-render', () => {
    dispose?.();
    dispose = undefined;
});
