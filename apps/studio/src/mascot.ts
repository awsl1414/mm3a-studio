import { mount } from 'svelte';
import './app.css';
import { themeStore } from './lib/stores';
import MascotPetApp from './MascotPetApp.svelte';

themeStore.hydrateFromStorage('mascot');

const target = document.getElementById('mascot-app');
if (!target) {
  throw new Error('未找到 #mascot-app 根元素');
}

mount(MascotPetApp, { target });
