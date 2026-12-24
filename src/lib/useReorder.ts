import { useEffect, useRef, useState } from "react";

const moved = (order: string[], id: string, to: number) => {
  const next = order.filter((x) => x !== id);
  next.splice(Math.max(0, Math.min(to, next.length)), 0, id);
  return next;
};

/**
 * Réordonne une liste à la poignée (souris, doigt) ou aux flèches du clavier.
 * Le glisser-déposer HTML est indisponible sous Windows dans une fenêtre qui accepte des fichiers.
 */
export function useReorder(ids: string[], onCommit: (ids: string[]) => void) {
  const [drag, setDrag] = useState<{ id: string; order: string[] } | null>(null);
  const list = useRef<HTMLDivElement>(null);
  const live = useRef({ drag, ids, onCommit });
  live.current = { drag, ids, onCommit };
  const dragging = drag?.id ?? null;

  // Suivi sur la fenêtre : la ligne change de place dans la page pendant le geste, ce qui
  // ferait perdre une capture du pointeur posée sur sa poignée.
  useEffect(() => {
    if (!dragging) return;
    const onMove = (e: PointerEvent) => {
      const { drag: d } = live.current;
      if (!d || !list.current) return;
      const others = [...list.current.querySelectorAll<HTMLElement>("[data-id]")].filter((el) => el.dataset.id !== d.id);
      const to = others.filter((el) => {
        const r = el.getBoundingClientRect();
        return r.top + r.height / 2 < e.clientY;
      }).length;
      if (d.order.indexOf(d.id) !== to) setDrag({ id: d.id, order: moved(d.order, d.id, to) });
      // Près du bord : la page défile pour atteindre le reste de la liste.
      const main = list.current.closest("main");
      if (main) {
        const r = main.getBoundingClientRect();
        if (e.clientY < r.top + 40) main.scrollBy(0, -12);
        else if (e.clientY > r.bottom - 40) main.scrollBy(0, 12);
      }
    };
    const onUp = () => {
      const { drag: d, ids: before, onCommit: commit } = live.current;
      if (d && d.order.join() !== before.join()) commit(d.order);
      setDrag(null);
    };
    const onCancel = () => setDrag(null);
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
    window.addEventListener("pointercancel", onCancel);
    window.addEventListener("blur", onCancel);
    return () => {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
      window.removeEventListener("pointercancel", onCancel);
      window.removeEventListener("blur", onCancel);
    };
  }, [dragging]);

  const handle = (id: string) => ({
    onPointerDown: (e: React.PointerEvent) => {
      if (e.button === 0) setDrag({ id, order: ids });
    },
    onKeyDown: (e: React.KeyboardEvent) => {
      const step = e.key === "ArrowUp" ? -1 : e.key === "ArrowDown" ? 1 : 0;
      if (!step) return;
      e.preventDefault();
      const to = ids.indexOf(id) + step;
      if (to >= 0 && to < ids.length) onCommit(moved(ids, id, to));
    },
  });

  return { list, order: drag?.order ?? ids, dragging, handle };
}
