import { describe, expect, test } from 'bun:test';
import { loadNotebookFont, notebookFonts } from '../packages/notebook/src/fonts';

describe('notebook fonts', () => {
  test('stacks are unique', () => {
    expect(new Set(notebookFonts.map((font) => font.css)).size).toBe(notebookFonts.length);
  });
  test('unknown or system stacks load nothing', () => {
    expect(loadNotebookFont('Comic Sans')).toBeUndefined();
    expect(loadNotebookFont('Arial, sans-serif')).toBeUndefined();
    expect(loadNotebookFont(null)).toBeUndefined();
  });
});
