# Skiu Vibrance

Bascule automatiquement la **vibrance numérique NVIDIA** selon le jeu au premier plan : couleurs
saturées en jeu, niveau normal sur le bureau. Inspiré de vibranceGUI, réécrit de zéro
(Tauri 2 + React + Rust).

## Ce que ça fait
- Niveau **Bureau** et niveau **Jeu par défaut**, plus un niveau personnalisé par jeu (renommable, avec la vraie icône de son `.exe`).
  Une suppression par erreur s'annule d'un clic.
- Détection **immédiate** du jeu au premier plan : Windows signale chaque changement de fenêtre
  (relevé de secours chaque seconde, ou toutes les 300 ms si Windows refuse la surveillance),
  sur l'écran du jeu seulement ou sur tous les écrans, y compris les jeux UWP / Xbox
  (hébergés par `ApplicationFrameHost.exe`).
- **Délai avant le retour au bureau** (aucun à 5 s, 1,5 s par défaut) : un Alt+Tab rapide ne fait
  pas clignoter les couleurs. **Transition progressive** facultative (0,25 à 2 s).
- **Règles de détection** par jeu : titre de fenêtre (pour `javaw.exe`, `launcher.exe`…), dossier
  d'installation, ou **dossier entier** (tous les programmes d'une bibliothèque Steam, par exemple).
  La règle la plus précise l'emporte ; une règle désactivée bloque aussi les autres.
  « Tester la règle » montre les fenêtres reconnues, ou le critère qui bloque ; « Dupliquer » part d'une règle existante.
- **Trouver mes jeux** : jeux installés avec Steam, Epic Games, GOG, Battle.net, Riot Games, EA, Ubisoft
  Connect et Xbox, à cocher. Un `.exe` ou un raccourci se dépose aussi directement sur la fenêtre.
- **Jeu inconnu** passé en plein écran : une notification Windows, l'écran principal et la zone de
  notification proposent de l'ajouter ou de ne plus le proposer (désactivable).
- Liste des jeux avec recherche, tri par nom ou ordre personnalisé, et modification de plusieurs jeux à la fois.
- **Raccourcis clavier globaux** facultatifs : pause, niveau + ou − 5 %.
- **Export, import et sauvegardes** : un seul fichier pour changer de PC ; les 10 dernières versions des
  réglages sont gardées dans le dossier `backups`, à côté de `settings.json`.
- Mode **« plein écran = jeu »** : toute application en plein écran reçoit le niveau Jeu, sauf les
  exclusions (navigateurs et lecteurs vidéo par défaut, à compléter depuis la liste des fenêtres ouvertes). Depuis l'écran principal, un clic l'ajoute
  à la liste ou l'exclut.
- **Reconnexion du pilote** : si le pilote NVIDIA ne répond pas au démarrage (lancement avec Windows)
  ou après sa mise à jour, l'application retente seule (5 s, puis délai doublé jusqu'à 2 min),
  sans redémarrage. Bouton « Réessayer » dans l'interface.
- **Auto-correction** : toutes les 3 s, le niveau réel du pilote est relu et réappliqué si un jeu
  (plein écran exclusif), un changement de résolution ou le Panneau NVIDIA l'a modifié.
- Niveaux automatiquement bornés à la plage réelle du pilote (0–100 % en DVC étendu, 50–100 % en DVC classique).
- **Aperçu** pendant 12 s du niveau Jeu par défaut ou de celui d'un jeu précis, pause (une heure,
  jusqu'au redémarrage ou sans limite),
  thème clair / sombre / auto.
- Zone de notification : icône selon l'état (en jeu, en pause, sans pilote), infobulle en direct, niveaux
  et pause dans le menu. Fenêtre rouverte à la même place. Lancement
  avec Windows, restauration du niveau Bureau à la fermeture, y compris à la déconnexion ou à l'arrêt
  de Windows et avant l'installation d'une mise à jour.
- **Journal et diagnostic** : `skiu-vibrance.log` (jeux détectés, erreurs du pilote, rechargements),
  bouton « Copier le diagnostic » à joindre à une demande d'aide (sans ton nom d'utilisateur Windows), et « Ouvrir les journaux ».
- **Mises à jour automatiques** : vérification au démarrage puis toutes les 6 h. Une fenêtre annonce la
  nouvelle version et ses nouveautés : « Mettre à jour » l'installe et relance l'application,
  « Plus tard » la repropose au prochain démarrage. Si l'application est réduite dans la zone de
  notification, l'annonce attend la fin du jeu. Les mises à jour sont signées : une version non signée
  par la clé du projet est refusée.
- Réglages protégés : un fichier corrompu est conservé en `settings.json.bak` au lieu d'être écrasé.
  Une écriture impossible (fichier verrouillé, disque plein) est signalée et retentée automatiquement.
- Dialogue direct avec le pilote NVIDIA (NVAPI) : **aucune DLL tierce**, pas de dépendance 32 bits.
  `nvapi64.dll` n'est chargée que depuis `System32`.

Raccourcis : `Ctrl+1/2/3` pour changer d'onglet, flèches / `PgUp` / `PgDn` / `Maj`+flèches sur les curseurs,
`Échap` pour fermer la fenêtre d'ajout de jeu.

## Prérequis (une seule fois)
1. **Node.js LTS** — https://nodejs.org
2. **Rust** — https://rustup.rs (la version fixée dans `rust-toolchain.toml` s'installe toute seule)
3. **Visual Studio Build Tools** avec « Développement Desktop en C++ ».
4. WebView2 (déjà présent sur Windows 10/11 à jour).

## Installer
Double-clique **BUILD.bat**. À la fin, l'installateur `.exe` s'ouvre dans
`src-tauri\target\release\bundle\nsis`. `DEV.bat` lance la version de développement.

Si la clé de signature (voir plus bas) est présente sur la machine, `BUILD.bat` l'utilise et produit
aussi les fichiers de mise à jour ; sinon il construit l'installateur seul.

## Versions et feuille de route
Chaque version est un [jalon GitHub](https://github.com/Skillou/skiu-vibrance/milestones) qui regroupe ses tâches :
**0.8** première version publiée et finitions, **0.9** bêta, **1.0** version stable,
**1.1** au-delà de la vibrance, **1.2** confort. Pour choisir quoi faire, filtre par taille ou par « bon début ».
Ce qui a changé est dans [CHANGELOG.md](CHANGELOG.md).

Pour ajouter une tâche, crée une *issue* dans le bon jalon. Les tâches de départ viennent de
`.github/roadmap.json` : le workflow **Feuille de route** crée celles qui manquent, sans modifier le texte des autres.
`Closes #12` dans un commit poussé sur `main` ferme la tâche 12.

## Publier une nouvelle version
1. Au fil du travail, note les nouveautés dans `CHANGELOG.md`, sous « À venir ».
2. `npm run version:set 0.9.0` écrit la version partout et date la section du changelog.
3. Commit, puis `git tag v0.9.0` et `git push origin main v0.9.0`.
4. Le workflow **Release** construit l'installateur signé, publie la release et `latest.json`.
   Les applications installées annoncent la mise à jour, avec les nouveautés du changelog.

La signature utilise la clé `~/.tauri/skiu-vibrance.key` (et son mot de passe dans
`skiu-vibrance.key.password`), à enregistrer dans les secrets du dépôt GitHub sous
`TAURI_SIGNING_PRIVATE_KEY` et `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`. **Sauvegarde ces deux fichiers** :
sans eux, impossible de publier une mise à jour acceptée par les versions déjà installées.

## Développement
```bash
npm install
npm run tauri dev                 # application complète
npm run dev                       # interface seule dans le navigateur (mode démo)
cd src-tauri && cargo test --workspace    # logique (skiu-core) + accès Windows (skiu-win)
cargo test -p skiu-win -- --ignored       # lecture seule sur le vrai pilote (carte NVIDIA requise)
```
La CI (GitHub Actions) vérifie à chaque push : build de l'interface, `cargo fmt`, tests et clippy de
la logique sous Linux, puis clippy et tests de tout le workspace sous Windows, et la cohérence des
numéros de version.

## Limites connues
- **NVIDIA uniquement.** Sans carte NVIDIA, l'application s'ouvre et l'indique dans le diagnostic.
- Certains jeux en plein écran exclusif peuvent ignorer la vibrance du bureau ; le mode fenêtré sans
  bordure est le plus fiable.

## Structure
- `src/` interface React · `src-tauri/src` colle Tauri (commandes, zone de notification, surveillance)
- `src-tauri/crates/skiu-core` logique pure et testée (moteur, réglages, stockage)
- `src-tauri/crates/skiu-win` accès NVAPI / Windows

Projet indépendant, non affilié à vibranceGUI ni à NVIDIA.
