import { describe, expect, test } from 'bun:test';
import { getSchema, type JSONContent } from '@tiptap/core';
import { EditorState, NodeSelection } from '@tiptap/pm/state';
import { notebookExtensions } from '@cinnabar/notebook/extensions';
import { deleteTopLevelBlock } from '../packages/notebook/src/blockDelete';

const schema = getSchema(notebookExtensions(false));
const paragraph = (text: string): JSONContent => ({
  type: 'paragraph',
  content: [{ type: 'text', text }],
});
const stateOf = (...blocks: JSONContent[]) =>
  EditorState.create({ doc: schema.nodeFromJSON({ type: 'doc', content: blocks }) });
const positionOf = (state: EditorState, text: string) => {
  let found = -1;
  state.doc.descendants((node, pos) => {
    if (node.isTextblock && node.textContent === text) found = pos;
  });
  return found;
};
const texts = (state: EditorState) => state.doc.children.map((block) => block.textContent);

describe('deleting a top-level block', () => {
  test('removes a plain block and keeps its neighbours', () => {
    const state = stateOf(paragraph('a'), paragraph('b'), paragraph('c'));
    const next = state.apply(deleteTopLevelBlock(state, positionOf(state, 'b')));
    expect(texts(next)).toEqual(['a', 'c']);
  });

  test('from a block nested in columns, removes the whole columns block', () => {
    const columns: JSONContent = {
      type: 'columns',
      content: [
        { type: 'column', content: [paragraph('left')] },
        { type: 'column', content: [paragraph('right')] },
      ],
    };
    const state = stateOf(paragraph('before'), columns, paragraph('after'));
    const next = state.apply(deleteTopLevelBlock(state, positionOf(state, 'right')));
    expect(texts(next)).toEqual(['before', 'after']);
  });

  test('removing the only block leaves one empty paragraph, never an invalid document', () => {
    const state = stateOf(paragraph('only'));
    const next = state.apply(deleteTopLevelBlock(state, positionOf(state, 'only')));
    expect(next.doc.childCount).toBe(1);
    expect(next.doc.firstChild?.type.name).toBe('paragraph');
    expect(next.doc.textContent).toBe('');
  });

  test('deletes a block selected as a whole (columns, divider) from the selection position', () => {
    const columns: JSONContent = {
      type: 'columns',
      content: [
        { type: 'column', content: [paragraph('left')] },
        { type: 'column', content: [paragraph('right')] },
      ],
    };
    const state = stateOf(paragraph('a'), columns, { type: 'horizontalRule' }, paragraph('b'));
    for (const [index, expected] of [
      [1, ['a', '', 'b']],
      [2, ['a', 'leftright', 'b']],
    ] as const) {
      let pos = 0;
      for (let i = 0; i < index; i++) pos += state.doc.child(i).nodeSize;
      const selected = state.apply(state.tr.setSelection(NodeSelection.create(state.doc, pos)));
      const next = selected.apply(deleteTopLevelBlock(selected, selected.selection.from));
      expect(texts(next)).toEqual(expected);
    }
  });
});
