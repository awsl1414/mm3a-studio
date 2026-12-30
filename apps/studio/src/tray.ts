import { mount } from 'svelte';
import './app.css';
import { glassStore, themeStore } from './lib/stores';
import TrayApp from './TrayApp.svelte';

themeStore.hydrateFromStorage('popover');
glassStore.hydrateFromStorage();

const target = document.getElementById('tray-app');
if (!target) {
  throw new Error('未找到 #tray-app 根元素');
}

mount(TrayApp, { target });
