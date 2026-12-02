import { describe, expect, it, vi } from 'vite-plus/test';

import { controllerName, registerControllers } from '../stimulus';

describe('controllerName', () => {
    it('follows the stimulus-rails naming convention', () => {
        expect(controllerName('./controllers/comment_form_controller.js')).toBe('comment-form');
        expect(controllerName('./controllers/hello_controller.js')).toBe('hello');
        expect(controllerName('./controllers/users/list_item_controller.js')).toBe('users--list-item');
    });
});

describe('registerControllers', () => {
    it('registers each module under its identifier', () => {
        const application = { register: vi.fn() };
        const Hello = class {};

        registerControllers(application, { './controllers/hello_controller.js': { default: Hello } });

        expect(application.register).toHaveBeenCalledWith('hello', Hello);
    });
});
