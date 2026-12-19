/** Colour data for user-pickable tags (tab colour, profile icon/accent colour). Data, not styling. */
export interface Swatch { id: string; name: string; hex: string }
export const SWATCHES: Swatch[] = [
  { id: 'violet', name: 'Violet', hex: '#7c5cff' },
  { id: 'blue', name: 'Blue', hex: '#6ea8ff' },
  { id: 'cyan', name: 'Cyan', hex: '#5ce1e6' },
  { id: 'green', name: 'Green', hex: '#7ee787' },
  { id: 'amber', name: 'Amber', hex: '#ffd479' },
  { id: 'orange', name: 'Orange', hex: '#ff9a62' },
  { id: 'red', name: 'Red', hex: '#ff6b81' },
  { id: 'pink', name: 'Pink', hex: '#ff7ac6' },
];
