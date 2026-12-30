import { mount } from 'svelte';
import './app.css';
import App from './App.svelte';
import { glassStore, themeStore } from './lib/stores';

themeStore.hydrateFromStorage('main');
glassStore.hydrateFromStorage();

const target = document.getElementById('app');
if (!target) {
  throw new Error('未找到 #app 根元素');
}

mount(App, { target });
