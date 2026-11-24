export interface NotebookFont {
  label: string;
  /** What this font is for; shown to the AI so each face keeps a distinct job. */
  role?: string;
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
    role: 'clean sans for tables, data and dense reference facts',
    load: () => import('@fontsource-variable/inter'),
  },
  {
    label: 'Instrument Serif',
    css: "'Instrument Serif', Georgia, serif",
    role: 'the notebook title and major section headings (editorial display type)',
    load: () => import('@fontsource/instrument-serif'),
  },
  {
    label: 'JetBrains Mono',
    css: "'JetBrains Mono Variable', monospace",
    role: 'code, commands, identifiers and formula labels',
    load: () => import('@fontsource-variable/jetbrains-mono'),
  },
  {
    label: 'Patrick Hand',
    css: "'Patrick Hand', 'Comic Sans MS', cursive",
    role: 'friendly tips, callout text, takeaways and short summaries',
    load: () => import('@fontsource/patrick-hand'),
  },
  {
    label: 'Patrick Hand SC',
    css: "'Patrick Hand SC', 'Comic Sans MS', cursive",
    role: 'short small-caps labels and tags such as KEY IDEA, DEFINITION, WARNING (four words or fewer)',
    load: () => import('@fontsource/patrick-hand-sc'),
  },
  {
    label: 'Reenie Beanie',
    css: "'Reenie Beanie', 'Comic Sans MS', cursive",
    role: 'quick scribbled asides and reminders of one or two lines; it renders small, so use fontSize 20 or more',
    load: () => import('@fontsource/reenie-beanie'),
  },
  {
    label: 'Short Stack',
    css: "'Short Stack', 'Comic Sans MS', cursive",
    role: 'mnemonics, memory tricks and fun facts',
    load: () => import('@fontsource/short-stack'),
  },
  {
    label: 'Edu NSW ACT Foundation',
    css: "'Edu NSW ACT Foundation Variable', 'Comic Sans MS', cursive",
    role: 'school-style worked examples, step-by-step solutions and practice questions',
    load: () => import('@fontsource-variable/edu-nsw-act-foundation'),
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

export const MAX_EMBEDDED_FONTS = 20;
const MAX_FONT_BYTES = 2 * 1024 * 1024;
const formats = {
  woff2: { mime: 'font/woff2', magic: [[0x77, 0x4f, 0x46, 0x32]] },
  otf: { mime: 'font/otf', magic: [[0x4f, 0x54, 0x54, 0x4f]] },
  ttf: {
    mime: 'font/ttf',
    magic: [
      [0, 1, 0, 0],
      [0x74, 0x72, 0x75, 0x65],
    ],
  },
} as const;
export const fontSource = /^data:font\/(woff2|otf|ttf);base64,[A-Za-z0-9+/]+={0,2}$/;

export interface ImportedFont {
  id: string;
  label: string;
  css: string;
  dataUrl: string;
}

const fontCss = (id: string) => `'cinnabar-font-${id}', sans-serif`;

// cyrb53: a small non-cryptographic hash; ids only need to be stable per file.
function hashBytes(bytes: Uint8Array) {
  let h1 = 0xdeadbeef;
  let h2 = 0x41c6ce57;
  for (const byte of bytes) {
    h1 = Math.imul(h1 ^ byte, 2654435761);
    h2 = Math.imul(h2 ^ byte, 1597334677);
  }
  h1 = Math.imul(h1 ^ (h1 >>> 16), 2246822507) ^ Math.imul(h2 ^ (h2 >>> 13), 3266489909);
  h2 = Math.imul(h2 ^ (h2 >>> 16), 2246822507) ^ Math.imul(h1 ^ (h1 >>> 13), 3266489909);
  return (4294967296 * (2097151 & h2) + (h1 >>> 0)).toString(16);
}

function toBase64(bytes: Uint8Array) {
  let binary = '';
  for (let i = 0; i < bytes.length; i += 0x8000)
    binary += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return btoa(binary);
}

/** Validates a font file's name, size and header, and returns it ready to embed. */
export function importNotebookFont(fileName: string, bytes: Uint8Array): ImportedFont {
  const extension = /\.([a-z0-9]+)$/i.exec(fileName)?.[1]?.toLowerCase();
  if (!extension || !(extension in formats)) throw new Error('Unsupported font file.');
  if (bytes.length > MAX_FONT_BYTES) throw new Error('Font file is too large (2 MB maximum).');
  const format = formats[extension as keyof typeof formats];
  if (!format.magic.some((magic) => magic.every((byte, index) => bytes[index] === byte)))
    throw new Error('File is not a valid font.');
  const id = hashBytes(bytes);
  const label =
    fileName
      .replace(/\.[^.]+$/, '')
      // eslint-disable-next-line no-control-regex
      .replace(/[\u0000-\u001f]/g, '')
      .trim()
      .slice(0, 60) || 'Imported font';
  return {
    id,
    label,
    css: fontCss(id),
    dataUrl: `data:${format.mime};base64,${toBase64(bytes)}`,
  };
}

/** Font picker entries for a notebook's embedded fonts. */
export function embeddedFontChoices(fonts: Record<string, { label: string }> | undefined) {
  return Object.entries(fonts ?? {}).map(([id, font]) => ({ label: font.label, css: fontCss(id) }));
}

/** Registers embedded fonts with the browser; the returned function removes them again. */
export function registerEmbeddedFonts(fonts: Record<string, { dataUrl: string }> | undefined) {
  const faces = Object.entries(fonts ?? {}).map(([id, font]) => {
    const face = new FontFace(`cinnabar-font-${id}`, `url(${font.dataUrl})`);
    document.fonts.add(face);
    void face.load().catch(() => undefined);
    return face;
  });
  return () => faces.forEach((face) => document.fonts.delete(face));
}
