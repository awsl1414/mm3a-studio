import { mount } from 'svelte';
import './app.css';
import App from './App.svelte';
import { glassStore, themeStore } from './lib/stores';
import { inferInitialPlatformOs, isTauriRuntime } from './lib/transport';

const initialOs = inferInitialPlatformOs();
document.documentElement.dataset.os = initialOs;
document.documentElement.dataset.macosOverlay =
  isTauriRuntime() && initialOs === 'macos' ? '1' : '0';

themeStore.hydrateFromStorage('main');
glassStore.hydrateFromStorage();

const target = document.getElementById('app');
if (!target) {
  throw new Error('未找到 #app 根元素');
}

mount(App, { target });
