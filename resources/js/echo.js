import Echo from 'laravel-echo';
import Pusher from 'pusher-js';

const env = import.meta.env;

/**
 * Authorizes private channels with the page's current CSRF token. Echo would keep the token of the
 * first page it loaded on, which signing in replaces without a full reload, so every private
 * subscription after that would fail with a 419.
 */
export function authorizer(channel) {
    return {
        authorize(socketId, callback) {
            fetch('/broadcasting/auth', {
                method: 'POST',
                credentials: 'same-origin',
                headers: {
                    Accept: 'application/json',
                    'X-CSRF-TOKEN': document.querySelector('meta[name="csrf-token"]')?.content ?? '',
                    'X-Socket-ID': socketId,
                },
                body: new URLSearchParams({ socket_id: socketId, channel_name: channel.name }),
            })
                .then((response) => {
                    if (!response.ok) throw new Error(`Couldn't authorize ${channel.name}: ${response.status}`);

                    return response.json();
                })
                .then((data) => callback(null, data))
                .catch((error) => callback(error, null));
        },
    };
}

// Without Reverb credentials the page still works; it just has no live streams...
export const echo = env.VITE_REVERB_APP_KEY
    ? new Echo({
          broadcaster: 'reverb',
          Pusher,
          key: env.VITE_REVERB_APP_KEY,
          wsHost: env.VITE_REVERB_HOST,
          wsPort: env.VITE_REVERB_PORT ?? 80,
          wssPort: env.VITE_REVERB_PORT ?? 443,
          forceTLS: (env.VITE_REVERB_SCHEME ?? 'https') === 'https',
          enabledTransports: ['ws', 'wss'],
          namespace: false,
          authorizer,
          // turbo-laravel-rust sends X-Socket-ID itself, only once the socket has an id...
          withoutInterceptors: true,
      })
    : null;
