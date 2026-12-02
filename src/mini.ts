import './themes.css';
import './base.css';
import './fonts.css';
import { mount } from 'svelte';
import MiniPlayer from './MiniPlayer.svelte';
import { followLook } from './lib/look';
followLook();
mount(MiniPlayer, { target: document.getElementById('mini')! });
