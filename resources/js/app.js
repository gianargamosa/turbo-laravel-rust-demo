import '@hotwired/turbo';
import { Application } from '@hotwired/stimulus';
import { connectEcho } from 'turbo-laravel-rust';

import { echo } from './echo';
import { registerControllers } from './stimulus';
import './welcome';

connectEcho(echo);

registerControllers(Application.start(), import.meta.glob('./controllers/**/*_controller.js', { eager: true }));
