import type { EditorState, Transaction } from '@tiptap/pm/state';

/**
 * Deletes the top-level block that contains `pos`, so containers such as columns, toggles
 * and callouts go as a whole. The last remaining block becomes an empty paragraph, since a
 * notebook always needs one block.
 */
export function deleteTopLevelBlock(state: EditorState, pos: number): Transaction {
  const inside = state.doc.resolve(Math.min(pos + 1, state.doc.content.size));
  const from = inside.depth ? inside.before(1) : pos;
  const block = state.doc.nodeAt(from);
  if (!block) return state.tr;
  const to = from + block.nodeSize;
  return state.doc.childCount === 1
    ? state.tr.replaceWith(from, to, state.schema.nodes.paragraph.create())
    : state.tr.delete(from, to);
}
