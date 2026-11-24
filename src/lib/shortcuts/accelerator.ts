export interface KeyEventLike {
  code: string;
  metaKey: boolean;
  ctrlKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
}

const PUNCTUATION: Record<string, string> = {
  Equal: '=',
  Minus: '-',
  Comma: ',',
  Period: '.',
  Slash: '/',
  Semicolon: ';',
  Quote: "'",
  BracketLeft: '[',
  BracketRight: ']',
  Backslash: '\\',
  Backquote: '`',
};

const NAMED = new Set([
  'Space',
  'Enter',
  'Tab',
  'Backspace',
  'Delete',
  'Home',
  'End',
  'PageUp',
  'PageDown',
  'ArrowUp',
  'ArrowDown',
  'ArrowLeft',
  'ArrowRight',
]);

function keyName(code: string): string | null {
  if (/^Key[A-Z]$/.test(code)) return code.slice(3);
  if (/^Digit\d$/.test(code)) return code.slice(5);
  if (/^F([1-9]|1\d|2[0-4])$/.test(code)) return code;
  if (code in PUNCTUATION) return PUNCTUATION[code];
  return NAMED.has(code) ? code : null;
}

/** Build a muda-style accelerator (`CmdOrCtrl+Shift+L`) from a key event; null for modifier-only or unsupported keys. */
export function eventToAccelerator(e: KeyEventLike, isMac: boolean): string | null {
  const key = keyName(e.code);
  if (!key) return null;
  const cmdOrCtrl = isMac ? e.metaKey : e.ctrlKey;
  const parts: string[] = [];
  if (cmdOrCtrl) parts.push('CmdOrCtrl');
  if (isMac && e.ctrlKey) parts.push('Ctrl');
  if (e.altKey) parts.push('Alt');
  if (e.shiftKey) parts.push('Shift');
  if (!isMac && e.metaKey) parts.push('Super');
  parts.push(key);
  return parts.join('+');
}

/** Split an accelerator into display chips, e.g. `CmdOrCtrl+Shift+L` → `['Cmd','Shift','L']`. */
export function acceleratorLabels(accelerator: string, isMac: boolean): string[] {
  const tokens = accelerator.endsWith('+')
    ? [...accelerator.slice(0, -2).split('+').filter(Boolean), '+']
    : accelerator.split('+');
  return tokens.map((t) => {
    if (/^(cmdorctrl|commandorcontrol)$/i.test(t)) return isMac ? 'Cmd' : 'Ctrl';
    if (/^(super|cmd|command|meta)$/i.test(t)) return isMac ? 'Cmd' : 'Win';
    if (/^(alt|option)$/i.test(t)) return isMac ? 'Opt' : 'Alt';
    return t.replace(/^Arrow/, '');
  });
}
