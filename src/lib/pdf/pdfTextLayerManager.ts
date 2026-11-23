/**
 * Manages PDF.js textLayer selection behavior and WebKit/Blink empty-space selection handling.
 *
 * In WebKit and Blink (Chrome, Safari, macOS WebKit in Tauri), dragging text selection
 * across absolute-positioned textLayer spans into empty space causes the browser to reset
 * the selection anchor/focus to child offset 0 (the top-left of the page), unexpectedly
 * selecting all text above the starting point.
 *
 * This manager implements the canonical Mozilla PDF.js endOfContent synchronization:
 * 1. An endOfContent element is appended to each active textLayer.
 * 2. On mouse drag, endOfContent expands to cover the page with z-index 0 (under text spans).
 * 3. On selectionchange, endOfContent is positioned immediately adjacent to the active selection endpoint.
 * 4. Drags into empty space hit endOfContent rather than resetting to child 0 at the top of the container.
 */

const textLayers = new Map<HTMLElement, HTMLElement>();
let selectionAbortController: AbortController | null = null;
let isPointerDown = false;
let prevRange: Range | null = null;
let isFirefoxCached: boolean | null = null;

const overlays = new WeakMap<HTMLElement, HTMLElement>();
let paintFrame = 0;

interface Bar {
  left: number;
  top: number;
  right: number;
  bottom: number;
}

/** Collects client rects of only the selected text nodes inside one layer. */
function selectedTextRects(layer: HTMLElement, selection: Selection): DOMRect[] {
  const raw: DOMRect[] = [];
  for (let i = 0; i < selection.rangeCount; i++) {
    const range = selection.getRangeAt(i);
    if (!range.intersectsNode(layer)) continue;
    const walker = document.createTreeWalker(layer, NodeFilter.SHOW_TEXT);
    // Start near the range start instead of scanning every span from the top.
    if (layer.contains(range.startContainer)) walker.currentNode = range.startContainer;
    let node: Node | null =
      walker.currentNode.nodeType === Node.TEXT_NODE ? walker.currentNode : walker.nextNode();
    for (; node; node = walker.nextNode()) {
      if (!range.intersectsNode(node)) {
        if (range.comparePoint(node, 0) > 0) break;
        continue;
      }
      const part = document.createRange();
      part.selectNodeContents(node);
      if (range.compareBoundaryPoints(Range.START_TO_START, part) > 0) {
        part.setStart(range.startContainer, range.startOffset);
      }
      if (range.compareBoundaryPoints(Range.END_TO_END, part) < 0) {
        part.setEnd(range.endContainer, range.endOffset);
      }
      raw.push(...part.getClientRects());
    }
  }
  return raw;
}

/** Merges span rects into one bar per line: O(n log n), bridging only word-sized gaps. */
function mergeLineBars(rects: DOMRect[], bounds: DOMRect): Bar[] {
  const valid = rects
    .map((r) => ({
      left: Math.max(r.left, bounds.left),
      top: Math.max(r.top, bounds.top),
      right: Math.min(r.right, bounds.right),
      bottom: Math.min(r.bottom, bounds.bottom),
    }))
    .filter((r) => r.right - r.left > 0.5 && r.bottom - r.top > 0.5)
    .sort((a, b) => a.top - b.top);

  const lines: Bar[][] = [];
  let band: Bar | null = null;
  for (const r of valid) {
    const center = (r.top + r.bottom) / 2;
    if (band && center >= band.top && center <= band.bottom) {
      lines[lines.length - 1].push(r);
    } else {
      band = r;
      lines.push([r]);
    }
  }

  const bars: Bar[] = [];
  for (const line of lines) {
    line.sort((a, b) => a.left - b.left);
    const top = Math.min(...line.map((r) => r.top));
    const bottom = Math.max(...line.map((r) => r.bottom));
    const maxGap = (bottom - top) * 0.6;
    let bar: Bar = { left: line[0].left, top, right: line[0].right, bottom };
    for (let i = 1; i < line.length; i++) {
      if (line[i].left - bar.right <= maxGap) {
        bar.right = Math.max(bar.right, line[i].right);
      } else {
        bars.push(bar);
        bar = { left: line[i].left, top, right: line[i].right, bottom };
      }
    }
    bars.push(bar);
  }
  return bars;
}

const BAR_STYLE =
  'position:absolute;border-radius:3px;background:rgba(0,122,255,0.38);will-change:left,width;transition:left 40ms linear,width 40ms linear';

function paintSelection(layer: HTMLElement, overlay: HTMLElement, selection: Selection | null) {
  const hasRange = !!selection && !selection.isCollapsed && selection.rangeCount > 0;
  if (!hasRange && overlay.childElementCount === 0) return;
  const layerRect = layer.getBoundingClientRect();
  overlay.style.width = layer.style.width;
  overlay.style.height = layer.style.height;
  const bars = hasRange ? mergeLineBars(selectedTextRects(layer, selection), layerRect) : [];

  // Reuse bars by index so edges glide sideways instead of jumping per character.
  while (overlay.children.length > bars.length) overlay.lastElementChild?.remove();
  bars.forEach((r, i) => {
    let bar = overlay.children[i] as HTMLElement | undefined;
    if (!bar) {
      bar = document.createElement('div');
      bar.style.cssText = BAR_STYLE;
      overlay.append(bar);
    }
    bar.style.left = `${((r.left - layerRect.left) / layerRect.width) * 100}%`;
    bar.style.top = `${((r.top - layerRect.top) / layerRect.height) * 100}%`;
    bar.style.width = `${((r.right - r.left) / layerRect.width) * 100}%`;
    bar.style.height = `${((r.bottom - r.top) / layerRect.height) * 100}%`;
  });
}

function paintAll() {
  const selection = document.getSelection();
  for (const layer of textLayers.keys()) {
    const overlay = overlays.get(layer);
    if (overlay) paintSelection(layer, overlay, selection);
  }
}

function schedulePaint() {
  if (paintFrame) return;
  paintFrame = requestAnimationFrame(() => {
    paintFrame = 0;
    paintAll();
  });
}

interface Caret {
  node: Node;
  offset: number;
}

function caretAt(x: number, y: number): Caret | null {
  const range = document.caretRangeFromPoint?.(x, y);
  if (range) return { node: range.startContainer, offset: range.startOffset };
  const pos = document.caretPositionFromPoint?.(x, y);
  return pos ? { node: pos.offsetNode, offset: pos.offset } : null;
}

const spanDistance = (rect: DOMRect, x: number, y: number) =>
  Math.max(rect.top - y, 0, y - rect.bottom) * 3 + Math.max(rect.left - x, 0, x - rect.right);

/**
 * Maps a pointer position to the nearest text caret, so a drag never extends past the cursor
 * (native hit-testing falls through to the end of the page in gaps between spans).
 */
function nearestCaret(x: number, y: number, cache: Map<HTMLElement, DOMRect[]>): Caret | null {
  const hit = document.elementFromPoint(x, y);
  if (hit instanceof HTMLElement && hit.dataset.searchItem !== undefined) {
    const caret = caretAt(x, y);
    if (caret && hit.contains(caret.node)) return caret;
  }

  let layer: HTMLElement | null = null;
  let best = Infinity;
  for (const candidate of textLayers.keys()) {
    const d = spanDistance(candidate.getBoundingClientRect(), x, y);
    if (d < best) {
      best = d;
      layer = candidate;
    }
  }
  if (!layer) return null;

  const spans = [...layer.querySelectorAll<HTMLElement>('[data-search-item]')];
  let rects = cache.get(layer);
  if (!rects) {
    rects = spans.map((span) => span.getBoundingClientRect());
    cache.set(layer, rects);
  }
  let target = -1;
  best = Infinity;
  rects.forEach((rect, i) => {
    if (rect.width === 0 || !spans[i].firstChild) return;
    const d = spanDistance(rect, x, y);
    if (d < best) {
      best = d;
      target = i;
    }
  });
  if (target < 0) return null;

  const rect = rects[target];
  const span = spans[target];
  const caret = caretAt(
    Math.min(Math.max(x, rect.left + 0.5), rect.right - 0.5),
    (rect.top + rect.bottom) / 2,
  );
  if (caret && span.contains(caret.node)) return caret;
  const text = span.firstChild as Node;
  return {
    node: text,
    offset: x <= (rect.left + rect.right) / 2 ? 0 : (text.textContent?.length ?? 0),
  };
}

function scrollParent(el: HTMLElement): HTMLElement | null {
  for (let p = el.parentElement; p; p = p.parentElement) {
    if (/(auto|scroll)/.test(getComputedStyle(p).overflowY) && p.scrollHeight > p.clientHeight) {
      return p;
    }
  }
  return null;
}

/** Pointer-driven selection: anchor at mousedown, focus snapped to the nearest caret under the cursor. */
function startDragSelection(textLayerDiv: HTMLElement, event: MouseEvent) {
  if (event.button !== 0 || event.detail !== 1 || event.shiftKey) return;
  const cache = new Map<HTMLElement, DOMRect[]>();
  const anchor = nearestCaret(event.clientX, event.clientY, cache);
  if (!anchor) return;

  event.preventDefault();
  window.getSelection()?.removeAllRanges();

  const scroller = scrollParent(textLayerDiv);
  const startX = event.clientX;
  const startY = event.clientY;
  let x = startX;
  let y = startY;
  let moved = false;
  let frame = 0;

  const update = () => {
    frame = 0;
    if (scroller) {
      const box = scroller.getBoundingClientRect();
      const edge = Math.max(0, 40 - (y - box.top), 40 - (box.bottom - y));
      const speed = Math.min(edge, 40) * 0.5;
      if (speed > 0) {
        scroller.scrollTop += y > (box.top + box.bottom) / 2 ? speed : -speed;
        cache.clear();
        frame = requestAnimationFrame(update);
      }
    }
    const focus = nearestCaret(x, y, cache);
    if (focus) {
      window.getSelection()?.setBaseAndExtent(anchor.node, anchor.offset, focus.node, focus.offset);
    }
  };

  const onMove = (e: MouseEvent) => {
    x = e.clientX;
    y = e.clientY;
    if (!moved && Math.hypot(x - startX, y - startY) < 3) return;
    moved = true;
    if (!frame) frame = requestAnimationFrame(update);
  };
  const stop = () => {
    window.removeEventListener('mousemove', onMove);
    window.removeEventListener('mouseup', stop);
    window.removeEventListener('blur', stop);
    if (frame) cancelAnimationFrame(frame);
  };
  window.addEventListener('mousemove', onMove);
  window.addEventListener('mouseup', stop);
  window.addEventListener('blur', stop);
}

function resetLayer(endDiv: HTMLElement, textLayerDiv: HTMLElement) {
  textLayerDiv.append(endDiv);
  endDiv.style.width = '';
  endDiv.style.height = '';
  textLayerDiv.classList.remove('selecting');
}

function enableGlobalSelectionListener() {
  if (selectionAbortController) return;
  if (typeof document === 'undefined') return;

  selectionAbortController = new AbortController();
  const { signal } = selectionAbortController;

  document.addEventListener(
    'pointerdown',
    () => {
      isPointerDown = true;
    },
    { signal },
  );

  document.addEventListener(
    'pointerup',
    () => {
      isPointerDown = false;
      textLayers.forEach(resetLayer);
    },
    { signal },
  );

  window.addEventListener(
    'blur',
    () => {
      isPointerDown = false;
      textLayers.forEach(resetLayer);
    },
    { signal },
  );

  document.addEventListener(
    'keyup',
    () => {
      if (!isPointerDown) {
        textLayers.forEach(resetLayer);
      }
    },
    { signal },
  );

  document.addEventListener(
    'selectionchange',
    () => {
      schedulePaint();
      const selection = document.getSelection();
      if (!selection || selection.rangeCount === 0) {
        textLayers.forEach(resetLayer);
        return;
      }

      const activeTextLayers = new Set<HTMLElement>();
      for (let i = 0; i < selection.rangeCount; i++) {
        const range = selection.getRangeAt(i);
        for (const textLayerDiv of textLayers.keys()) {
          if (!activeTextLayers.has(textLayerDiv) && range.intersectsNode(textLayerDiv)) {
            activeTextLayers.add(textLayerDiv);
          }
        }
      }

      for (const [textLayerDiv, endDiv] of textLayers) {
        if (activeTextLayers.has(textLayerDiv)) {
          textLayerDiv.classList.add('selecting');
        } else {
          resetLayer(endDiv, textLayerDiv);
        }
      }

      const firstEntry = textLayers.values().next().value;
      if (!firstEntry) return;

      if (isFirefoxCached === null) {
        isFirefoxCached =
          typeof getComputedStyle !== 'undefined' &&
          getComputedStyle(firstEntry).getPropertyValue('-moz-user-select') === 'none';
      }
      if (isFirefoxCached) return;

      const range = selection.getRangeAt(0);
      const modifyStart = Boolean(
        prevRange &&
        (range.compareBoundaryPoints(Range.END_TO_END, prevRange) === 0 ||
          range.compareBoundaryPoints(Range.START_TO_END, prevRange) === 0),
      );

      let anchor: Node | null = modifyStart ? range.startContainer : range.endContainer;
      if (anchor && anchor.nodeType === Node.TEXT_NODE) {
        anchor = anchor.parentNode;
      }

      const parentTextLayer = (anchor as HTMLElement | null)?.parentElement?.closest(
        '.textLayer',
      ) as HTMLElement | null;
      const endDiv = parentTextLayer ? textLayers.get(parentTextLayer) : null;
      if (endDiv && parentTextLayer && anchor && anchor.parentElement) {
        endDiv.style.width = parentTextLayer.style.width;
        endDiv.style.height = parentTextLayer.style.height;
        anchor.parentElement.insertBefore(endDiv, modifyStart ? anchor : anchor.nextSibling);
      }
      prevRange = range.cloneRange();
    },
    { signal },
  );
}

/**
 * Binds an active text layer container for smooth selection across fragmented spans and margins.
 * Returns an unbind function to clean up when the page unmounts or re-renders.
 */
export function bindTextLayerSelection(textLayerDiv: HTMLElement): () => void {
  let endDiv = textLayerDiv.querySelector<HTMLDivElement>(':scope > .endOfContent');
  if (!endDiv) {
    endDiv = document.createElement('div');
    endDiv.className = 'endOfContent';
    textLayerDiv.append(endDiv);
  }

  const overlay = document.createElement('div');
  overlay.className = 'selectionOverlay';
  overlay.setAttribute('aria-hidden', 'true');
  overlay.style.cssText =
    'position:absolute;inset:0;z-index:9;pointer-events:none;user-select:none;-webkit-user-select:none';
  // Sibling, not child: a page-sized node inside the text layer skews the browser's drag hit-testing.
  textLayerDiv.before(overlay);
  overlays.set(textLayerDiv, overlay);

  const handleMouseDown = (event: MouseEvent) => {
    textLayerDiv.classList.add('selecting');
    startDragSelection(textLayerDiv, event);
  };
  textLayerDiv.addEventListener('mousedown', handleMouseDown);

  textLayers.set(textLayerDiv, endDiv);
  enableGlobalSelectionListener();

  return () => {
    textLayerDiv.removeEventListener('mousedown', handleMouseDown);
    textLayers.delete(textLayerDiv);
    overlays.delete(textLayerDiv);
    overlay.remove();
    endDiv?.remove();
    if (textLayers.size === 0) {
      selectionAbortController?.abort();
      selectionAbortController = null;
      prevRange = null;
      isFirefoxCached = null;
    }
  };
}
