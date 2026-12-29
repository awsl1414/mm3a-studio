import { mount } from 'svelte';
import './app.css';
import TrayApp from './TrayApp.svelte';

const target = document.getElementById('tray-app');
if (!target) {
  throw new Error('未找到 #tray-app 根元素');
}

mount(TrayApp, { target });
