/** Touches acceptées, d'après leur code Windows : `e.code` désigne une position du clavier
 *  américain, et donnerait la mauvaise lettre sur un clavier AZERTY. */
function keyName(vk: number): string | null {
  if (vk >= 65 && vk <= 90) return `Key${String.fromCharCode(vk)}`;
  if (vk >= 48 && vk <= 57) return `Digit${vk - 48}`;
  if (vk >= 96 && vk <= 105) return `Numpad${vk - 96}`;
  if (vk >= 112 && vk <= 123) return `F${vk - 111}`;
  const others: Record<number, string> = {
    33: "PageUp",
    34: "PageDown",
    35: "End",
    36: "Home",
    37: "ArrowLeft",
    38: "ArrowUp",
    39: "ArrowRight",
    40: "ArrowDown",
    45: "Insert",
    46: "Delete",
    107: "NumpadAdd",
    109: "NumpadSubtract",
  };
  return others[vk] ?? null;
}

type KeyLike = Pick<KeyboardEvent, "keyCode" | "ctrlKey" | "altKey" | "shiftKey" | "metaKey">;

/** Raccourci tapé. `null` : touche seule ou non prise en charge (la saisie continue). */
export function hotkeyFrom(e: KeyLike): string | null {
  const key = keyName(e.keyCode);
  if (!key || e.metaKey) return null;
  // Sans Ctrl ni Alt, une lettre serait volée à toutes les applications.
  if (!e.ctrlKey && !e.altKey && !/^F\d+$/.test(key)) return null;
  return [e.ctrlKey && "Ctrl", e.altKey && "Alt", e.shiftKey && "Shift", key].filter(Boolean).join("+");
}

const LABELS: Record<string, string> = {
  Shift: "Maj",
  ArrowUp: "↑",
  ArrowDown: "↓",
  ArrowLeft: "←",
  ArrowRight: "→",
  PageUp: "Page préc.",
  PageDown: "Page suiv.",
  Home: "Début",
  End: "Fin",
  Insert: "Inser",
  Delete: "Suppr",
  NumpadAdd: "Pavé +",
  NumpadSubtract: "Pavé −",
};

export const hotkeyLabel = (combo: string) =>
  combo
    .split("+")
    .map((k) => LABELS[k] ?? k.replace(/^Key|^Digit/, "").replace(/^Numpad/, "Pavé "))
    .join(" + ");
