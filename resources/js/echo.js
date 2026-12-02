import Echo from 'laravel-echo';
import Pusher from 'pusher-js';

const env = import.meta.env;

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
          // turbo-laravel-rust sends X-Socket-ID itself, only once the socket has an id...
          withoutInterceptors: true,
      })
    : null;
