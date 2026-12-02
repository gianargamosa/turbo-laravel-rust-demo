/**
 * The Stimulus identifier for a controller file, following stimulus-rails' naming:
 * `./controllers/hello_world_controller.js` is `hello-world`, and
 * `./controllers/users/list_controller.js` is `users--list`.
 */
export function controllerName(path) {
    return path
        .replace(/^.*?controllers\//, '')
        .replace(/_controller\.js$/, '')
        .replaceAll('/', '--')
        .replaceAll('_', '-');
}

/** Register every controller module from an `import.meta.glob` of the controllers folder. */
export function registerControllers(application, modules) {
    for (const [path, module] of Object.entries(modules)) {
        application.register(controllerName(path), module.default);
    }
}
