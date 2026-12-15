import './themes.css';
import './sidebar-position.css';
import './base.css';
import './fonts.css';
import { mount } from 'svelte';
import { invoke } from '@tauri-apps/api/core';
import App from './App.svelte';
import { tooltips } from './lib/tooltip';
import { trackInputModality } from './lib/inputModality';
trackInputModality();
// Show the window once the splash has painted; the library fades in over it when its first view is ready.
requestAnimationFrame(() => void invoke('app_ready').catch(() => {}));
mount(App, { target: document.getElementById('app')! });
tooltips(document.body);
