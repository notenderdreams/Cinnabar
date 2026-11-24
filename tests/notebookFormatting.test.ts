import { describe, expect, test } from 'bun:test';
import { getSchema, type JSONContent } from '@tiptap/core';
import { isAllowedNotebookLink, notebookExtensions } from '@cinnabar/notebook/extensions';
import {
  createNotebook,
  parseNotebookFile,
  serializeNotebook,
  notebookText,
  type NotebookDocument,
} from '@cinnabar/notebook';

const schema = getSchema(notebookExtensions(false));

function paragraph(marks: JSONContent['marks']): JSONContent {
  return {
    type: 'doc',
    content: [{ type: 'paragraph', content: [{ type: 'text', text: 'styled', marks }] }],
  };
}

function reopened(content: JSONContent): JSONContent {
  const file = createNotebook();
  file.document = { ...file.document, content } satisfies NotebookDocument;
  return parseNotebookFile(serializeNotebook(file)).document.content;
}

describe('inline formatting persistence', () => {
  test('keeps strike, link, font and size through save and reopen', () => {
    const marks = [
      { type: 'strike' },
      { type: 'link', attrs: { href: 'https://example.com' } },
      {
        type: 'textStyle',
        attrs: { fontFamily: "'Inter Variable', Arial, sans-serif", fontSize: '20px' },
      },
    ];
    const content = reopened(paragraph(marks));
    const text = schema.nodeFromJSON(content).firstChild?.firstChild;
    expect(text?.marks.map((mark) => mark.type.name).sort()).toEqual([
      'link',
      'strike',
      'textStyle',
    ]);
    const style = text?.marks.find((mark) => mark.type.name === 'textStyle');
    expect(style?.attrs.fontFamily).toBe("'Inter Variable', Arial, sans-serif");
    expect(style?.attrs.fontSize).toBe('20px');
  });

  test('keeps inline code through save and reopen', () => {
    const content = reopened(paragraph([{ type: 'code' }]));
    expect(schema.nodeFromJSON(content).firstChild?.firstChild?.marks[0]?.type.name).toBe('code');
  });

  test('preserves a font stack nobody bundles so the CSS fallback can handle it', () => {
    const content = reopened(
      paragraph([{ type: 'textStyle', attrs: { fontFamily: 'Missing Face' } }]),
    );
    const style = schema.nodeFromJSON(content).firstChild?.firstChild?.marks[0];
    expect(style?.attrs.fontFamily).toBe('Missing Face');
  });

  test('text extraction for AI ignores font styling', () => {
    const content = paragraph([
      { type: 'textStyle', attrs: { fontFamily: 'Kalam', fontSize: '30px' } },
    ]);
    expect(notebookText(content)).toBe('styled');
  });

  test('opens a notebook with no font styling unchanged', () => {
    const plain: JSONContent = {
      type: 'doc',
      content: [{ type: 'paragraph', content: [{ type: 'text', text: 'plain' }] }],
    };
    const [block] = reopened(plain).content ?? [];
    expect(block?.content).toEqual(plain.content?.[0]?.content);
  });

  test('only http, https and mailto links are allowed, matching what saving accepts', () => {
    for (const href of ['https://a.test', 'HTTP://a.test', 'mailto:me@a.test'])
      expect(isAllowedNotebookLink(href)).toBe(true);
    for (const href of ['javascript:alert(1)', 'ftp://a.test', 'file:///etc/passwd', 'a.test'])
      expect(isAllowedNotebookLink(href)).toBe(false);
    const link = { type: 'link', attrs: { href: 'ftp://a.test' } };
    expect(() => reopened(paragraph([link]))).toThrow('Unsupported notebook link');
  });
});
