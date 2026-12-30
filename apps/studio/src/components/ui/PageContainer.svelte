<script lang="ts">
import type { Snippet } from 'svelte';

interface Props {
  class?: string;
  children: Snippet;
}

let { class: className = '', children }: Props = $props();
</script>

<div
  data-ui-primitive="page-container"
  class={`mx-auto w-full max-w-[1680px] space-y-4 sm:space-y-5 ${className}`.trim()}
>
  {@render children()}
</div>
