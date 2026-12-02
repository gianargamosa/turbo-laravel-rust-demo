import '@hotwired/turbo';
import { connectEcho } from 'turbo-laravel-rust';

import { echo } from './echo';
import './welcome';

connectEcho(echo);
