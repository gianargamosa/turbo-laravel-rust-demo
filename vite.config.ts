import tailwindcss from '@tailwindcss/vite';
import { wgslVitePlugin } from '@vgpu/wgsl/loader-vite';
import laravel from 'laravel-vite-plugin';
import { defineConfig, lazyPlugins } from 'vite-plus';

export default defineConfig({
    lint: {
        ignorePatterns: ['public/**', 'bootstrap/ssr/**', 'storage/**', '**/target/**', '**/node_modules/**'],
        options: { denyWarnings: true, typeAware: true, typeCheck: true },
    },
    fmt: {
        printWidth: 120,
        tabWidth: 4,
        singleQuote: true,
        ignorePatterns: ['**/*.md', '**/resources/views/**'],
    },
    plugins: lazyPlugins(() => [
        // The Laravel plugin starts a dev server, which it refuses to do in CI; tests don't need it.
        ...(process.env.VITEST
            ? []
            : [
                  laravel({
                      input: ['resources/css/app.css', 'resources/js/app.js'],
                      refresh: ['resources/views/**'],
                      // The Rust server uses HTTP by default.
                      detectTls: false,
                  }),
              ]),
        tailwindcss(),
        wgslVitePlugin(),
    ]),
    test: {
        environment: 'happy-dom',
        include: ['resources/js/**/*.test.js'],
    },
    resolve: {
        // A linked turbo-laravel-rust has its own node_modules: one Turbo must drive the page.
        dedupe: ['@hotwired/turbo', 'laravel-echo'],
    },
    server: {
        host: 'localhost',
        // The app writes to storage/ and Cargo to target/: neither is a change to the frontend.
        watch: { ignored: ['**/storage/**', '**/target/**'] },
    },
});
