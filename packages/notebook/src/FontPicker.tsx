import { useEffect, useId, useRef, useState, type KeyboardEvent } from 'react';
import { Check, ChevronDown } from 'lucide-react';
import { loadNotebookFont } from './fonts';

interface FontChoice {
  label: string;
  css: string;
}

/** Listbox that previews every font in its own face; '' means the default font. */
export function FontPicker({
  value,
  fonts,
  onPick,
}: {
  value: string;
  fonts: readonly FontChoice[];
  onPick: (css: string) => void;
}) {
  const items: FontChoice[] = [{ label: 'Default', css: '' }, ...fonts];
  const selected = items.findIndex((item) => item.css === value);
  const [open, setOpen] = useState(false);
  const [active, setActive] = useState(0);
  const root = useRef<HTMLDivElement>(null);
  const trigger = useRef<HTMLButtonElement>(null);
  const id = useId();
  const keyboard = useRef(false);

  const show = (byKeyboard: boolean) => {
    items.forEach((item) => void loadNotebookFont(item.css));
    keyboard.current = byKeyboard;
    setActive(Math.max(selected, 0));
    setOpen(true);
  };
  const close = (refocus: boolean) => {
    setOpen(false);
    if (refocus) trigger.current?.focus();
  };
  const onListKey = (event: KeyboardEvent) => {
    if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault();
      keyboard.current = true;
      setActive(
        (index) => (index + (event.key === 'ArrowDown' ? 1 : items.length - 1)) % items.length,
      );
    } else if (event.key === 'Home' || event.key === 'End') {
      event.preventDefault();
      keyboard.current = true;
      setActive(event.key === 'Home' ? 0 : items.length - 1);
    } else if (event.key === 'Enter' || event.key === ' ') {
      event.preventDefault();
      choose(active);
    } else if (event.key === 'Escape') {
      event.stopPropagation();
      close(true);
    }
  };
  const choose = (index: number) => {
    onPick(items[index].css);
    close(false);
  };

  // Keyboard users move real focus between options; mouse users keep focus in the editor.
  useEffect(() => {
    if (open && keyboard.current) document.getElementById(`${id}-${active}`)?.focus();
  }, [open, active, id]);

  useEffect(() => {
    if (!open) return;
    const outside = (event: PointerEvent) => {
      if (!root.current?.contains(event.target as Node)) setOpen(false);
    };
    document.addEventListener('pointerdown', outside);
    return () => document.removeEventListener('pointerdown', outside);
  }, [open]);

  return (
    <div className="notebook-font-picker" ref={root}>
      <button
        ref={trigger}
        type="button"
        className="notebook-font-trigger"
        aria-label="Font"
        aria-haspopup="listbox"
        aria-expanded={open}
        aria-controls={open ? id : undefined}
        // Keep the editor focused so the selection and toolbar stay put when clicking.
        onMouseDown={(event) => event.preventDefault()}
        onClick={() => (open ? close(false) : show(false))}
        onKeyDown={(event) => {
          if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
            event.preventDefault();
            show(true);
          }
        }}
      >
        <span>{items[selected]?.label ?? 'Custom'}</span>
        <ChevronDown size={13} aria-hidden="true" />
      </button>
      {open && (
        <div
          id={id}
          className="notebook-font-list"
          role="listbox"
          tabIndex={-1}
          aria-label="Font"
          onMouseDown={(event) => event.preventDefault()}
        >
          {items.map((item, index) => (
            <div
              key={item.css || 'default'}
              id={`${id}-${index}`}
              role="option"
              aria-selected={index === selected}
              data-active={index === active || undefined}
              style={item.css ? { fontFamily: item.css } : undefined}
              tabIndex={-1}
              onPointerEnter={() => {
                keyboard.current = false;
                setActive(index);
              }}
              onKeyDown={onListKey}
              onClick={() => choose(index)}
            >
              <span>{item.label}</span>
              {index === selected && <Check size={13} aria-hidden="true" />}
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
