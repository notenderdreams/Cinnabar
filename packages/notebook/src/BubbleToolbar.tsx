import { useEffect, useRef, useState } from 'react';
import { useEditorState } from '@tiptap/react';
import { BubbleMenu } from '@tiptap/react/menus';
import type { Editor } from '@tiptap/core';
import { isAllowedNotebookLink } from './extensions';
import { loadNotebookFont } from './fonts';

const marks = [
  ['bold', 'Bold', 'B', 'toggleBold'],
  ['italic', 'Italic', 'I', 'toggleItalic'],
  ['underline', 'Underline', 'U', 'toggleUnderline'],
  ['strike', 'Strikethrough', 'S', 'toggleStrike'],
  ['code', 'Code', '</>', 'toggleCode'],
] as const;

/** Floating formatting toolbar shown over a text selection. */
export function BubbleToolbar({
  editor,
  fonts,
}: {
  editor: Editor;
  fonts: readonly { label: string; css: string }[];
}) {
  const [linkOpen, setLinkOpen] = useState(false);
  const [href, setHref] = useState('');
  const [sizeDraft, setSizeDraft] = useState<string | null>(null);
  const linkInput = useRef<HTMLInputElement>(null);
  useEffect(() => {
    if (linkOpen) linkInput.current?.focus();
  }, [linkOpen]);
  useEffect(() => {
    const open = (event: KeyboardEvent) => {
      if (!(event.metaKey || event.ctrlKey) || event.key.toLowerCase() !== 'k') return;
      if (
        editor.state.selection.empty ||
        !editor.isEditable ||
        editor.isActive('codeBlock') ||
        editor.isActive('blockMath')
      )
        return;
      event.preventDefault();
      setHref((editor.getAttributes('link').href as string | undefined) ?? '');
      setLinkOpen(true);
    };
    const dom = editor.view.dom;
    dom.addEventListener('keydown', open);
    return () => dom.removeEventListener('keydown', open);
  }, [editor]);
  const state = useEditorState({
    editor,
    selector: ({ editor: instance }) => ({
      active: marks.map(([name]) => instance.isActive(name)),
      link: instance.isActive('link'),
      family: (instance.getAttributes('textStyle').fontFamily as string | undefined) ?? '',
      size: (instance.getAttributes('textStyle').fontSize as string | undefined) ?? '',
    }),
  });
  const run = () => editor.chain().focus();
  // Clamp only once typing is done, so "14" is not rewritten at "1".
  const commitSize = () => {
    if (sizeDraft === null) return;
    if (sizeDraft)
      run()
        .setFontSize(`${Math.max(8, Math.min(72, Number(sizeDraft)))}px`)
        .run();
    else run().unsetFontSize().run();
    setSizeDraft(null);
  };
  const applyLink = () => {
    if (isAllowedNotebookLink(href)) run().extendMarkRange('link').setLink({ href }).run();
    setLinkOpen(false);
  };
  return (
    <BubbleMenu
      editor={editor}
      className="notebook-bubble-menu"
      options={{ placement: 'top', onHide: () => setLinkOpen(false) }}
      shouldShow={({ editor: instance, state: view }) =>
        instance.isEditable &&
        !view.selection.empty &&
        !instance.isActive('codeBlock') &&
        !instance.isActive('blockMath')
      }
    >
      <div
        role="toolbar"
        aria-label="Selection formatting"
        onKeyDown={(event) => {
          if (event.key === 'Escape') {
            setLinkOpen(false);
            editor.commands.focus();
          }
        }}
      >
        {marks.map(([name, label, glyph, command], index) => (
          <button
            key={name}
            type="button"
            aria-label={label}
            title={label}
            aria-pressed={state.active[index]}
            onClick={() => run()[command]().run()}
          >
            {glyph}
          </button>
        ))}
        <button
          type="button"
          aria-label="Link"
          title="Link"
          aria-pressed={state.link}
          onClick={() => {
            if (state.link) run().unsetLink().run();
            else {
              setHref((editor.getAttributes('link').href as string | undefined) ?? '');
              setLinkOpen((open) => !open);
            }
          }}
        >
          ↗
        </button>
        <select
          aria-label="Font"
          value={state.family}
          onChange={(event) => {
            const css = event.target.value;
            void loadNotebookFont(css);
            if (css) run().setFontFamily(css).run();
            else run().unsetFontFamily().run();
          }}
        >
          <option value="">Default</option>
          {fonts.map((font) => (
            <option key={font.css} value={font.css}>
              {font.label}
            </option>
          ))}
        </select>
        <input
          type="number"
          aria-label="Font size"
          min="8"
          max="72"
          placeholder="Size"
          value={sizeDraft ?? state.size.replace(/px$/, '')}
          onChange={(event) => setSizeDraft(event.target.value)}
          onBlur={commitSize}
          onKeyDown={(event) => {
            if (event.key === 'Enter') {
              event.preventDefault();
              commitSize();
            }
          }}
        />
        <input
          type="color"
          aria-label="Text color"
          defaultValue="#222222"
          onChange={(event) => run().setColor(event.target.value).run()}
        />
        <input
          type="color"
          aria-label="Highlight color"
          defaultValue="#fff2a8"
          onChange={(event) => run().setHighlight({ color: event.target.value }).run()}
        />
        {linkOpen && (
          <input
            type="url"
            aria-label="Link URL"
            placeholder="https://"
            value={href}
            ref={linkInput}
            onChange={(event) => setHref(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === 'Enter') {
                event.preventDefault();
                applyLink();
              }
            }}
          />
        )}
      </div>
    </BubbleMenu>
  );
}
