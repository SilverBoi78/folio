import '@fontsource-variable/mona-sans/wdth.css';
import '@fontsource-variable/mona-sans/wdth-italic.css';
import '@fontsource-variable/geist-mono';
import '@fontsource-variable/newsreader';
import '@fontsource-variable/source-sans-3';
import '@fontsource-variable/figtree';
import '@fontsource-variable/jetbrains-mono';
import './styles/tokens.css';
import './styles/base.css';

import { mount } from 'svelte';
import App from './App.svelte';
import { createFolio } from './lib/backend';
import { isChromium } from './lib/engine';

const target = document.getElementById('app');
if (!target) throw new Error('missing #app element in index.html');

document.documentElement.classList.toggle('skips-offscreen', isChromium(navigator.userAgent));

export default mount(App, { target, props: { folio: await createFolio() } });
