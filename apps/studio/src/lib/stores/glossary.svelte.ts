import type { GlossaryCategoryId } from '../glossary/terms';

export class GlossaryStore {
  open = $state(false);
  activeCategory = $state<GlossaryCategoryId>('audio_basics');
  searchQuery = $state('');

  openModal(category?: GlossaryCategoryId): void {
    if (category) {
      this.activeCategory = category;
    }
    this.open = true;
  }

  close(): void {
    this.open = false;
  }

  setOpen(next: boolean): void {
    this.open = next;
  }

  selectCategory(category: GlossaryCategoryId): void {
    this.activeCategory = category;
  }

  setSearchQuery(query: string): void {
    this.searchQuery = query;
  }

  clearSearch(): void {
    this.searchQuery = '';
  }

  reset(): void {
    this.open = false;
    this.activeCategory = 'audio_basics';
    this.searchQuery = '';
  }
}

export const glossaryStore = new GlossaryStore();
