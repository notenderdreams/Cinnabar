import { useEffect, useRef, useState } from 'react';
import { useEditorState } from '@tiptap/react';
import { BubbleMenu } from '@tiptap/react/menus';
import type { Editor } from '@tiptap/core';
import { NodeSelection } from '@tiptap/pm/state';
import {
  Bold,
  Code,
  Italic,
  Link,
  Minus,
  Plus,
  Strikethrough,
  Trash2,
  Underline,
} from 'lucide-react';
import { deleteTopLevelBlock } from './blockDelete';
import { isAllowedNotebookLink } from './extensions';
import { FontPicker } from './FontPicker';
import { loadNotebookFont } from './fonts';

const marks = [
  ['bold', 'Bold', Bold, 'toggleBold'],
  ['italic', 'Italic', Italic, 'toggleItalic'],
  ['underline', 'Underline', Underline, 'toggleUnderline'],
  ['strike', 'Strikethrough', Strikethrough, 'toggleStrike'],
  ['code', 'Code', Code, 'toggleCode'],
] as const;

/** Floating formatting toolbar shown over a text selection. */
export function BubbleToolbar({
  editor,
  fonts,
  defaultSize,
}: {
  editor: Editor;
  fonts: readonly { label: string; css: string }[];
  defaultSize: number;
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
      blockSelected: instance.state.selection instanceof NodeSelection,
      family: (instance.getAttributes('textStyle').fontFamily as string | undefined) ?? '',
      size: (instance.getAttributes('textStyle').fontSize as string | undefined) ?? '',
    }),
  });
  const run = () => editor.chain().focus();
  const clampSize = (value: number) => Math.max(8, Math.min(72, Math.round(value)));
  const currentSize = () => Number(sizeDraft ?? parseFloat(state.size)) || defaultSize;
  // Typed sizes apply on blur/Enter, so "14" is not rewritten at "1".
  const commitSize = () => {
    if (sizeDraft === null) return;
    if (sizeDraft)
      run()
        .setFontSize(`${clampSize(Number(sizeDraft))}px`)
        .run();
    else run().unsetFontSize().run();
    setSizeDraft(null);
  };
  const stepSize = (delta: number) => {
    run()
      .setFontSize(`${clampSize(currentSize() + delta)}px`)
      .run();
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
        {marks.map(([name, label, Icon, command], index) => (
          <button
            key={name}
            type="button"
            aria-label={label}
            title={label}
            aria-pressed={state.active[index]}
            onClick={() => run()[command]().run()}
          >
            <Icon size={15} aria-hidden="true" />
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
          <Link size={15} aria-hidden="true" />
        </button>
        <span className="notebook-bubble-divider" role="separator" />
        <FontPicker
          value={state.family}
          fonts={fonts}
          onPick={(css) => {
            void loadNotebookFont(css);
            if (css) run().setFontFamily(css).run();
            else run().unsetFontFamily().run();
          }}
        />
        <div className="notebook-size-stepper" role="group" aria-label="Font size">
          <button
            type="button"
            aria-label="Decrease font size"
            disabled={currentSize() <= 8}
            onClick={() => stepSize(-1)}
          >
            <Minus size={13} aria-hidden="true" />
          </button>
          <input
            type="text"
            inputMode="numeric"
            aria-label="Font size in pixels"
            placeholder={String(defaultSize)}
            value={sizeDraft ?? (state.size ? String(Math.round(parseFloat(state.size))) : '')}
            onChange={(event) => setSizeDraft(event.target.value.replace(/\D/g, '').slice(0, 2))}
            onBlur={commitSize}
            onKeyDown={(event) => {
              if (event.key === 'Enter') {
                event.preventDefault();
                commitSize();
              } else if (event.key === 'ArrowUp' || event.key === 'ArrowDown') {
                event.preventDefault();
                stepSize(event.key === 'ArrowUp' ? 1 : -1);
              }
            }}
          />
          <button
            type="button"
            aria-label="Increase font size"
            disabled={currentSize() >= 72}
            onClick={() => stepSize(1)}
          >
            <Plus size={13} aria-hidden="true" />
          </button>
        </div>
        <span className="notebook-bubble-divider" role="separator" />
        <input
          type="color"
          aria-label="Text color"
          title="Text color"
          defaultValue="#222222"
          onChange={(event) => run().setColor(event.target.value).run()}
        />
        <input
          type="color"
          aria-label="Highlight color"
          title="Highlight color"
          defaultValue="#fff2a8"
          onChange={(event) => run().setHighlight({ color: event.target.value }).run()}
        />
        {state.blockSelected && (
          <>
            <span className="notebook-bubble-divider" role="separator" />
            <button
              type="button"
              className="notebook-bubble-danger"
              aria-label="Delete block"
              title="Delete block"
              onClick={() => {
                editor.view.dispatch(
                  deleteTopLevelBlock(editor.state, editor.state.selection.from).scrollIntoView(),
                );
                editor.commands.focus();
              }}
            >
              <Trash2 size={15} aria-hidden="true" />
            </button>
          </>
        )}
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
