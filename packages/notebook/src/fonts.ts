export interface NotebookFont {
  label: string;
  /** CSS stack; this exact string is what the document stores. */
  css: string;
  /** Loads the bundled face; absent for system stacks. Cached after first call. */
  load?: () => Promise<unknown>;
}

export const notebookFonts: readonly NotebookFont[] = [
  { label: 'Sans', css: 'Arial, sans-serif' },
  { label: 'Serif', css: 'Georgia, serif' },
  { label: 'Mono', css: 'monospace' },
  {
    label: 'Inter',
    css: "'Inter Variable', Arial, sans-serif",
    load: () => import('@fontsource-variable/inter'),
  },
  {
    label: 'Lora',
    css: "'Lora Variable', Georgia, serif",
    load: () => import('@fontsource-variable/lora'),
  },
  {
    label: 'JetBrains Mono',
    css: "'JetBrains Mono Variable', monospace",
    load: () => import('@fontsource-variable/jetbrains-mono'),
  },
  {
    label: 'Caveat',
    css: "Caveat, 'Comic Sans MS', cursive",
    load: () => import('@fontsource/caveat'),
  },
];

const loading = new Map<string, Promise<unknown>>();

/** Lazily loads the bundled face behind a stored stack; unknown stacks are ignored. */
export function loadNotebookFont(css: string | null | undefined) {
  const font = notebookFonts.find((entry) => entry.css === css);
  if (!font?.load) return;
  let pending = loading.get(font.css);
  if (!pending) {
    pending = font.load().catch(() => loading.delete(font.css));
    loading.set(font.css, pending);
  }
  return pending;
}

/** Loads every bundled face a document actually uses. */
export function loadDocumentFonts(content: unknown, defaultStack?: string) {
  const used = new Set<string>(defaultStack ? [defaultStack] : []);
  const walk = (value: unknown) => {
    if (Array.isArray(value)) return value.forEach(walk);
    if (!value || typeof value !== 'object') return;
    const record = value as Record<string, unknown>;
    const family = (record.attrs as Record<string, unknown> | undefined)?.fontFamily;
    if (typeof family === 'string') used.add(family);
    Object.values(record).forEach(walk);
  };
  walk(content);
  return Promise.all([...used].map((stack) => loadNotebookFont(stack) ?? Promise.resolve()));
}
