import { useCallback, useEffect, useMemo, useState } from 'react';
import { RotateCcw } from 'lucide-react';
import { acceleratorLabels, eventToAccelerator } from '../../lib/shortcuts/accelerator';
import {
  changeShortcut,
  getShortcutBindings,
  resetShortcut,
  type ShortcutBinding,
} from '../../utils/tauriBridge';

const IS_MAC = typeof navigator !== 'undefined' && /Mac|iPhone|iPad/.test(navigator.platform);

export function ShortcutEditor() {
  const [bindings, setBindings] = useState<ShortcutBinding[]>([]);
  const [recordingId, setRecordingId] = useState<string | null>(null);
  const [error, setError] = useState<{ id: string; message: string } | null>(null);

  useEffect(() => {
    let active = true;
    getShortcutBindings()
      .then((list) => active && setBindings(list))
      .catch(() => undefined);
    return () => {
      active = false;
    };
  }, []);

  const apply = useCallback(async (id: string, run: () => Promise<ShortcutBinding[]>) => {
    try {
      setBindings(await run());
      setError(null);
    } catch (err) {
      setError({ id, message: err instanceof Error ? err.message : String(err) });
    }
  }, []);

  useEffect(() => {
    if (!recordingId) return;
    const onKeyDown = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (e.key === 'Escape') {
        setRecordingId(null);
        return;
      }
      const bare = !(e.metaKey || e.ctrlKey || e.altKey || e.shiftKey);
      if (bare && (e.key === 'Backspace' || e.key === 'Delete')) {
        setRecordingId(null);
        void apply(recordingId, () => changeShortcut(recordingId, null));
        return;
      }
      const accelerator = eventToAccelerator(e, IS_MAC);
      if (!accelerator) return; // modifier-only or unsupported key: keep listening
      setRecordingId(null);
      void apply(recordingId, () => changeShortcut(recordingId, accelerator));
    };
    window.addEventListener('keydown', onKeyDown, true);
    return () => window.removeEventListener('keydown', onKeyDown, true);
  }, [recordingId, apply]);

  const groups = useMemo(() => {
    const map = new Map<string, ShortcutBinding[]>();
    for (const b of bindings) map.set(b.category, [...(map.get(b.category) ?? []), b]);
    return [...map];
  }, [bindings]);

  return (
    <div className="flex flex-col gap-4">
      {groups.map(([category, items]) => (
        <div key={category} className="flex flex-col gap-1.5">
          <span className="px-1 text-[10px] font-semibold tracking-wider text-zinc-400 uppercase">
            {category}
          </span>
          <div className="grid grid-cols-1 gap-1 rounded-xl border border-[var(--border)] bg-[var(--card)] p-2">
            {items.map((b) => {
              const recording = recordingId === b.id;
              const changed = b.accelerator !== b.default_accelerator;
              return (
                <div key={b.id} className="flex flex-col">
                  <div className="flex items-center rounded hover:bg-black/5 dark:hover:bg-white/5">
                    <button
                      type="button"
                      aria-label={`Change ${b.label} shortcut`}
                      onClick={() => {
                        setError(null);
                        setRecordingId(recording ? null : b.id);
                      }}
                      onBlur={() => recording && setRecordingId(null)}
                      className="flex min-w-0 flex-1 items-center justify-between gap-2 rounded px-1.5 py-1 text-left focus-visible:outline-2"
                    >
                      <span className="text-[11px] text-zinc-300">{b.label}</span>
                      <span className="flex items-center gap-1">
                        {recording ? (
                          <span className="border border-transparent px-1.5 py-0.5 font-mono text-[10px] text-zinc-400">
                            Press keys…
                          </span>
                        ) : b.accelerator ? (
                          acceleratorLabels(b.accelerator, IS_MAC).map((k, i) => (
                            <kbd
                              key={i}
                              className="rounded border border-[var(--border)] bg-[var(--secondary)] px-1.5 py-0.5 font-mono text-[10px] font-medium text-zinc-300 shadow-2xs"
                            >
                              {k}
                            </kbd>
                          ))
                        ) : (
                          <span className="border border-transparent px-1.5 py-0.5 font-mono text-[10px] text-zinc-500">
                            Unbound
                          </span>
                        )}
                      </span>
                    </button>
                    {changed && (
                      <button
                        type="button"
                        aria-label={`Reset ${b.label} shortcut`}
                        onClick={() => void apply(b.id, () => resetShortcut(b.id))}
                        className="rounded p-1 text-zinc-400 hover:text-[var(--foreground)] focus-visible:outline-2"
                      >
                        <RotateCcw className="h-3 w-3" />
                      </button>
                    )}
                  </div>
                  {error?.id === b.id && (
                    <span role="alert" className="px-1.5 pb-1 text-[10px] text-red-400">
                      {error.message}
                    </span>
                  )}
                </div>
              );
            })}
          </div>
        </div>
      ))}
    </div>
  );
}
