import { describe, expect, test } from 'bun:test';
import { acceleratorLabels, eventToAccelerator } from '../src/lib/shortcuts/accelerator';

const ev = (
  code: string,
  mods: Partial<Record<'metaKey' | 'ctrlKey' | 'altKey' | 'shiftKey', boolean>> = {},
) => ({
  code,
  metaKey: false,
  ctrlKey: false,
  altKey: false,
  shiftKey: false,
  ...mods,
});

describe('shortcut accelerators', () => {
  test('maps key events to muda accelerators per platform', () => {
    expect(eventToAccelerator(ev('KeyL', { metaKey: true, shiftKey: true }), true)).toBe(
      'CmdOrCtrl+Shift+L',
    );
    expect(eventToAccelerator(ev('KeyL', { ctrlKey: true, shiftKey: true }), false)).toBe(
      'CmdOrCtrl+Shift+L',
    );
    expect(eventToAccelerator(ev('KeyL', { ctrlKey: true }), true)).toBe('Ctrl+L');
    expect(eventToAccelerator(ev('Equal', { metaKey: true }), true)).toBe('CmdOrCtrl+=');
    expect(eventToAccelerator(ev('Digit3', { metaKey: true, altKey: true }), true)).toBe(
      'CmdOrCtrl+Alt+3',
    );
    expect(eventToAccelerator(ev('F5'), false)).toBe('F5');
  });

  test('ignores modifier-only and unsupported keys', () => {
    expect(eventToAccelerator(ev('ShiftLeft', { shiftKey: true }), true)).toBeNull();
    expect(eventToAccelerator(ev('MetaLeft', { metaKey: true }), true)).toBeNull();
    expect(eventToAccelerator(ev('IntlBackslash'), true)).toBeNull();
  });

  test('labels chips for display', () => {
    expect(acceleratorLabels('CmdOrCtrl+Shift+L', true)).toEqual(['Cmd', 'Shift', 'L']);
    expect(acceleratorLabels('CmdOrCtrl+Shift+L', false)).toEqual(['Ctrl', 'Shift', 'L']);
    expect(acceleratorLabels('CmdOrCtrl++', false)).toEqual(['Ctrl', '+']);
    expect(acceleratorLabels('Alt+ArrowLeft', true)).toEqual(['Opt', 'Left']);
  });
});
