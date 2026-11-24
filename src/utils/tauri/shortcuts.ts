import { commands } from '../../lib/bindings';
import { unwrapNativeResult } from './runtime';

type NativeMenuHandler = (action: string) => void;
const nativeMenuHandlers = new Set<NativeMenuHandler>();
let globalNativeMenuUnlisten: (() => void) | null = null;
let isSettingUpNativeMenu = false;

export function listenToNativeMenuEvents(handler: NativeMenuHandler): () => void {
  // Each subscription owns its entry, even when callers reuse a callback.
  const subscription: NativeMenuHandler = (action) => handler(action);
  nativeMenuHandlers.add(subscription);

  if (!globalNativeMenuUnlisten && !isSettingUpNativeMenu) {
    isSettingUpNativeMenu = true;
    import('@tauri-apps/api/event')
      .then(({ listen }) => {
        return listen<string>('native-menu-action', (event) => {
          nativeMenuHandlers.forEach((h) => {
            try {
              h(event.payload);
            } catch (err) {
              console.error('Menu handler dispatch error:', err);
            }
          });
        });
      })
      .then((unlisten) => {
        isSettingUpNativeMenu = false;
        if (nativeMenuHandlers.size === 0) {
          unlisten();
        } else {
          globalNativeMenuUnlisten = unlisten;
        }
      })
      .catch((err) => {
        isSettingUpNativeMenu = false;
        console.warn('Failed to listen to native menu events:', err);
      });
  }

  return () => {
    nativeMenuHandlers.delete(subscription);
    if (nativeMenuHandlers.size === 0 && globalNativeMenuUnlisten) {
      const unlisten = globalNativeMenuUnlisten;
      globalNativeMenuUnlisten = null;
      unlisten();
    }
  };
}

export interface ShortcutBinding {
  id: string;
  label: string;
  default_accelerator: string | null;
  accelerator: string | null;
  category: string;
  description: string;
}

export function getShortcutBindings(): Promise<ShortcutBinding[]> {
  return commands.getRegisteredShortcuts();
}

/** Bind `id` to `accelerator` (`null` unbinds); rejects with the native conflict or parse message. */
export async function changeShortcut(
  id: string,
  accelerator: string | null,
): Promise<ShortcutBinding[]> {
  return unwrapNativeResult(await commands.changeShortcut(id, accelerator));
}

export async function resetShortcut(id: string): Promise<ShortcutBinding[]> {
  return unwrapNativeResult(await commands.resetShortcut(id));
}
