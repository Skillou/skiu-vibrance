import { Download, History, Upload } from "lucide-react";
import { useCallback, useState } from "react";
import { api } from "../api";
import { plural } from "../lib/games";
import type { BackupInfo, Settings, Toast } from "../types";
import { Sheet } from "./Sheet";

const when = (ms: number) => new Date(ms).toLocaleString("fr-FR", { weekday: "short", day: "numeric", month: "long", hour: "2-digit", minute: "2-digit" });

const summary = (games: number, desktop: number, game: number) => `${plural(games, "jeu", "jeux")} · bureau ${desktop}\u00a0% · jeu ${game}\u00a0%`;

/** Export, import et sauvegardes automatiques des réglages. */
export function DataSection({ settings, toast }: { settings: Settings; toast: Toast }) {
  const [incoming, setIncoming] = useState<Settings | null>(null);
  const [backups, setBackups] = useState<BackupInfo[] | null>(null);
  const closeImport = useCallback(() => setIncoming(null), []);
  const closeBackups = useCallback(() => setBackups(null), []);

  const exportFile = async () => {
    try {
      if (await api.exportSettings()) toast("Réglages exportés");
    } catch {
      toast("Impossible d'écrire ce fichier");
    }
  };
  const pick = async () => {
    try {
      const s = await api.pickImport();
      if (s) setIncoming(s);
    } catch {
      toast("Ce fichier ne contient pas de réglages Skiu Vibrance : rien n'a changé");
    }
  };
  const confirmImport = async () => {
    const s = incoming!;
    setIncoming(null);
    try {
      await api.applyImport(s);
      toast("Réglages importés. Les anciens sont dans les sauvegardes.");
    } catch {
      toast("Import impossible : rien n'a changé");
    }
  };
  const restore = async (b: BackupInfo) => {
    setBackups(null);
    try {
      await api.restoreBackup(b.savedAt);
      toast("Sauvegarde restaurée. Les réglages précédents sont gardés.");
    } catch {
      toast("Cette sauvegarde est illisible");
    }
  };

  return (
    <section className="glass group">
      <div className="row">
        <div>
          <strong>Exporter ou importer</strong>
          <p>Un seul fichier avec tes jeux et tes réglages, pour changer de PC ou les partager.</p>
        </div>
        <div className="row-ctl btn-row">
          <button className="btn" onClick={exportFile}>
            <Upload size={15} /> Exporter…
          </button>
          <button className="btn" onClick={pick}>
            <Download size={15} /> Importer…
          </button>
        </div>
      </div>
      <div className="row">
        <div>
          <strong>Sauvegardes automatiques</strong>
          <p>Les 10 dernières versions de tes réglages sont conservées sur ce PC.</p>
        </div>
        <div className="row-ctl">
          <button className="btn" onClick={() => api.backups().then(setBackups).catch(() => toast("Sauvegardes illisibles"))}>
            <History size={15} /> Restaurer…
          </button>
        </div>
      </div>

      {incoming && (
        <Sheet
          title="Remplacer tes réglages ?"
          hint="Tes jeux et tes réglages actuels seront remplacés. Ils resteront disponibles dans les sauvegardes."
          onClose={closeImport}
          footer={
            <>
              <button className="btn" onClick={closeImport}>
                Annuler
              </button>
              <button className="btn primary" onClick={confirmImport}>
                Remplacer
              </button>
            </>
          }
        >
          <dl className="compare">
            <div>
              <dt>Actuels</dt>
              <dd>{summary(settings.games.length, settings.desktop, settings.gameDefault)}</dd>
            </div>
            <div>
              <dt>Fichier</dt>
              <dd>{summary(incoming.games.length, incoming.desktop, incoming.gameDefault)}</dd>
            </div>
          </dl>
        </Sheet>
      )}

      {backups && (
        <Sheet title="Restaurer une sauvegarde" hint="Tes réglages actuels seront sauvegardés avant d'être remplacés." onClose={closeBackups}>
          <div className="sheet-list">
            {backups.length === 0 && <div className="sheet-empty">Aucune sauvegarde pour l'instant : la première est créée quand tu modifies un réglage.</div>}
            {backups.map((b) => (
              <button key={b.savedAt} className="sheet-row" onClick={() => restore(b)}>
                <History size={16} />
                <span className="sheet-row-text">
                  <strong>{when(b.savedAt)}</strong>
                  <code>{summary(b.games, b.desktop, b.gameDefault)}</code>
                </span>
              </button>
            ))}
          </div>
        </Sheet>
      )}
    </section>
  );
}
