export type PointerDragHandlers<P> = {
  onStart: (payload: P) => void;
  onMove: (payload: P, event: PointerEvent) => void;
  onUp: (payload: P | null, moved: boolean) => void;
  onCancel: (payload: P | null, moved: boolean) => void;
};

const THRESHOLD = 8;

export function createPointerDrag<P>(handlers: PointerDragHandlers<P>) {
  let pending: { payload: P; x: number; y: number } | null = null;
  let started = false;
  let payload: P | null = null;

  function detach() {
    window.removeEventListener("pointermove", onMove);
    window.removeEventListener("pointerup", onUp);
    window.removeEventListener("pointercancel", onCancelEvent);
    window.removeEventListener("keydown", onKey);
    window.removeEventListener("blur", onCancelEvent);
  }

  function settle(cancelled: boolean) {
    if (!pending) return;
    const moved = started;
    const current = moved ? payload : null;
    pending = null;
    started = false;
    payload = null;
    detach();
    if (cancelled) handlers.onCancel(current, moved);
    else handlers.onUp(current, moved);
  }

  function onMove(event: Event) {
    if (!pending) return;
    const pointer = event as PointerEvent;
    if (!started) {
      if (Math.hypot(pointer.clientX - pending.x, pointer.clientY - pending.y) < THRESHOLD) return;
      started = true;
      payload = pending.payload;
      handlers.onStart(payload);
    }
    if (payload) handlers.onMove(payload, pointer);
  }
  function onUp() {
    settle(false);
  }
  function onCancelEvent() {
    settle(true);
  }
  function onKey(event: Event) {
    const key = event as KeyboardEvent;
    if (key.key !== "Escape") return;
    key.preventDefault();
    settle(true);
  }

  function begin(next: P, event: PointerEvent) {
    if (pending) return;
    pending = { payload: next, x: event.clientX, y: event.clientY };
    started = false;
    payload = null;
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
    window.addEventListener("pointercancel", onCancelEvent);
    window.addEventListener("keydown", onKey);
    window.addEventListener("blur", onCancelEvent);
  }

  return { begin, cancel: () => settle(true) };
}