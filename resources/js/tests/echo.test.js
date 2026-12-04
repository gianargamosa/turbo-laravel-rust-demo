import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';

import { authorizer } from '../echo';

function authorize(channelName) {
    return new Promise((resolve) => {
        authorizer({ name: channelName }).authorize('1234.5678', (error, data) => resolve({ error, data }));
    });
}

beforeEach(() => {
    document.head.innerHTML = '<meta name="csrf-token" content="before-sign-in">';
    globalThis.fetch = vi.fn(async () => new Response(JSON.stringify({ auth: 'key:signature' }), { status: 200 }));
});

afterEach(() => {
    vi.restoreAllMocks();
});

describe('authorizer', () => {
    it('sends the CSRF token the page has now', async () => {
        document.head.innerHTML = '<meta name="csrf-token" content="after-sign-in">';

        const { error, data } = await authorize('private-users.1.chats');
        const [url, options] = fetch.mock.calls[0];

        expect(error).toBeNull();
        expect(data).toEqual({ auth: 'key:signature' });
        expect(url).toBe('/broadcasting/auth');
        expect(options.headers['X-CSRF-TOKEN']).toBe('after-sign-in');
        expect(options.body.get('channel_name')).toBe('private-users.1.chats');
        expect(options.body.get('socket_id')).toBe('1234.5678');
    });

    it('reports a refused subscription', async () => {
        fetch.mockResolvedValueOnce(new Response('', { status: 419 }));

        const { error, data } = await authorize('private-users.1.chats');

        expect(error.message).toContain('419');
        expect(data).toBeNull();
    });
});
