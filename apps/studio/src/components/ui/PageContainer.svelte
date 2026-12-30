<script lang="ts">
import type { Snippet } from 'svelte';
import { useViewActive } from '../../lib/view-active-context';

interface Props {
  class?: string;
  children: Snippet;
}

let { class: className = '', children }: Props = $props();

const isViewActive = useViewActive();
let active = $derived(isViewActive());
</script>

<div
  data-ui-primitive={active ? 'page-container' : 'page-container-inactive'}
  class={`mx-auto w-full max-w-[1680px] space-y-4 sm:space-y-5 ${className}`.trim()}
>
  {@render children()}
</div>
