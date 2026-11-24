import { describe, expect, test } from 'bun:test';
import {
  createNotebook,
  parseNotebookFile,
  serializeNotebook,
  embeddedFontChoices,
  importNotebookFont,
  notebookFonts,
} from '@cinnabar/notebook';

const woff2 = new Uint8Array([0x77, 0x4f, 0x46, 0x32, 1, 2, 3, 4]);
const ttf = new Uint8Array([0, 1, 0, 0, 9, 9]);

describe('importing a font file', () => {
  test('accepts ttf, otf and woff2 and returns an embeddable font', () => {
    const font = importNotebookFont('My Font.woff2', woff2);
    expect(font.label).toBe('My Font');
    expect(font.dataUrl.startsWith('data:font/woff2;base64,')).toBe(true);
    expect(importNotebookFont('a.ttf', ttf).dataUrl.startsWith('data:font/ttf;base64,')).toBe(true);
    expect(importNotebookFont('a.otf', new Uint8Array([0x4f, 0x54, 0x54, 0x4f, 1])).label).toBe(
      'a',
    );
  });
  test('rejects wrong extensions, mismatched contents and oversized files', () => {
    expect(() => importNotebookFont('a.exe', woff2)).toThrow('Unsupported font file');
    expect(() => importNotebookFont('a.woff2', ttf)).toThrow('not a valid');
    expect(() => importNotebookFont('a.woff2', new Uint8Array(2 * 1024 * 1024 + 1))).toThrow(
      'too large',
    );
  });
  test('the same file always gets the same id', () => {
    expect(importNotebookFont('a.woff2', woff2).id).toBe(importNotebookFont('b.woff2', woff2).id);
  });
});

describe('embedded fonts in a notebook file', () => {
  test('survive save and reopen and show up as font choices', () => {
    const file = createNotebook();
    const font = importNotebookFont('Brand.woff2', woff2);
    file.document.fonts = { [font.id]: { label: font.label, dataUrl: font.dataUrl } };
    const reopened = parseNotebookFile(serializeNotebook(file));
    expect(reopened.document.fonts?.[font.id]?.label).toBe('Brand');
    const choices = embeddedFontChoices(reopened.document.fonts);
    expect(choices).toEqual([{ label: 'Brand', css: font.css }]);
    expect(notebookFonts.some((entry) => entry.css === font.css)).toBe(false);
  });
  test('a notebook without fonts opens unchanged', () => {
    const reopened = parseNotebookFile(serializeNotebook(createNotebook()));
    expect(reopened.document.fonts).toBeUndefined();
    expect(embeddedFontChoices(reopened.document.fonts)).toEqual([]);
  });
  test('rejects a font that is not an embedded font data URL', () => {
    const file = createNotebook();
    file.document.fonts = { x: { label: 'Bad', dataUrl: 'https://evil.test/f.woff2' } };
    expect(() => serializeNotebook(file)).toThrow('Invalid notebook font');
  });
});
