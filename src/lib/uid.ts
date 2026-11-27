/** Identifiant unique d'un jeu ajouté depuis l'interface. */
export const uid = () => (crypto.randomUUID ? crypto.randomUUID() : String(Date.now() + Math.random()));
