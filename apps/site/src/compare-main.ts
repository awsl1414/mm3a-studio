import { mount } from 'svelte';
import './app.css';
import CompareApp from './CompareApp.svelte';

const target = document.getElementById('app');
if (!target) {
  throw new Error('Missing #app root element');
}

mount(CompareApp, { target });
