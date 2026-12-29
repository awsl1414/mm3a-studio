import { mount } from 'svelte';
import './app.css';
import TrayApp from './TrayApp.svelte';

const target = document.getElementById('tray-app');
if (!target) {
  throw new Error('Missing #tray-app root element');
}

mount(TrayApp, { target });
