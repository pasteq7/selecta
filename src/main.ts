import './themes.css';
import './sidebar-position.css';
import './base.css';
import './fonts.css';
import { mount } from 'svelte';
import { invoke } from '@tauri-apps/api/core';
import App from './App.svelte';
import { tooltips } from './lib/tooltip';
import { trackInputModality } from './lib/inputModality';
import { restoreLook } from './lib/look';
import { startFromLook } from './lib/appearance.svelte';
restoreLook();
startFromLook();
trackInputModality();
// Show the window once the splash has painted in its theme (the second frame); the library fades in over it
// when its first view is ready.
requestAnimationFrame(() => requestAnimationFrame(() => void invoke('app_ready').catch(() => {})));
mount(App, { target: document.getElementById('app')! });
tooltips(document.body);
