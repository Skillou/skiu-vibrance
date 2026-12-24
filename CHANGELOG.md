# Journal des versions

Format inspiré de [Keep a Changelog](https://keepachangelog.com/fr/1.1.0/), numérotation
[SemVer](https://semver.org/lang/fr/). La section d'une version est affichée telle quelle dans
l'application quand elle propose la mise à jour : phrases courtes, écrites pour les joueurs.

## [À venir]

## [0.8.1] - 2026-12-24

- Un jeu déplacé ou désinstallé est signalé dans la liste, et tu peux indiquer son nouvel emplacement.
- Un bouton actualise la liste des fenêtres ouvertes pendant l'ajout d'un jeu.
- Les programmes à exclure du mode « plein écran = jeu » se choisissent parmi les fenêtres ouvertes.
- Retirer une exclusion peut s'annuler, et la liste d'origine se rétablit d'un clic.
- Les nouveautés d'une mise à jour s'affichent sous forme de vraie liste.
- Le diagnostic copié ne contient plus ton nom d'utilisateur Windows.
- Le journal suit l'heure de Windows et distingue une mise à jour d'une fermeture de session.

## [0.8.0] - 2026-12-22

Première version publiée.

- Vibrance NVIDIA automatique : un niveau pour le bureau, un pour les jeux, et un par jeu si besoin.
- Détection immédiate du jeu, y compris les jeux Xbox, avec règles par titre ou par dossier.
- Mode « plein écran = jeu », délai avant le retour au bureau et transition progressive.
- Reconnexion automatique si le pilote NVIDIA ne répond pas ou vient d'être mis à jour.
- Niveau du bureau rétabli à la fermeture, à la déconnexion et à l'arrêt de Windows.
- Annonce des nouvelles versions au démarrage, jamais pendant une partie.
- Diagnostic à copier en un clic pour demander de l'aide.
