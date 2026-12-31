<script lang="ts">
import type { Component } from 'svelte';
import { setViewActiveContext, type ViewActiveGetter } from '../view-active-context';

let { isActive, child: Child }: { isActive: ViewActiveGetter; child: Component } = $props();
setViewActiveContext(() => isActive());
</script>

<Child />
