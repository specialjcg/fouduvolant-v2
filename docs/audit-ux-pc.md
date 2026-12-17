# Audit d'ergonomie — usage sur PC

2026-12-17 · parcours organisateur joué en local (Firefox), tournoi de test « Audit UX » : 10 équipes, 2 poules, 3 terrains.
Écrans : 1366×768 (portable bas de gamme) et 1920×1080. Vue publique testée en 1920×1080.

Non couvert : tableau final, classement, imprévus en tableau (à refaire une fois ces correctifs passés), test avec un vrai bénévole.

## Bloquant

| # | Problème | Où | Effet | Correction proposée |
|---|---|---|---|---|
| B1 | **Les fenêtres de confirmation s'ouvrent hors de l'écran.** `main` garde une transformation après son animation d'entrée (`animation: rise … both`), donc le `position: fixed` de la fenêtre se cale sur `main` et plus sur l'écran. Sur l'onglet Terrains (page de ~2000 px), les boutons sont à y = 1065 sur un écran de 768. | `index.html:41`, `View/HeldRequest.elm` | Score hors règles BWF, correction en cascade, tirage provisoire : l'organisateur ne voit qu'un voile gris, sans bouton. | `animation-fill-mode: backwards` au lieu de `both` (ou sortir la fenêtre de `main`). |
| B2 | **Suppression d'un tournoi en un clic**, sans confirmation. | `View/List.elm:41`, `Main.elm:111` | Un clic sur ✕ efface un tournoi entier. | Confirmation qui nomme le tournoi, ou archivage. |
| B3 | **« Réinitialiser » sans confirmation** : tournoi (relance à vide), tableau final, match (↺). Le bouton rouge du tournoi est collé à « Lancer les poules » / « Terrains → ». | `View/Pools.elm:73`, `View/Bracket.elm:33`, `View/Board.elm:219,463` | Perte de tous les scores sur un mauvais clic. | Confirmation explicite ; éloigner le bouton rouge des boutons courants. |

## Gênant

| # | Problème | Où | Correction proposée |
|---|---|---|---|
| G1 | **Aucun formulaire ne réagit à Entrée** : création de tournoi, ajout d'équipe, saisie de score. Tout passe par la souris. | tout le front (aucun `onSubmit`) | `Html.form` + `onSubmit` ; Entrée dans le 2ᵉ champ de score = OK. |
| G2 | **Les terrains ne tiennent pas dans l'écran.** Un terrain ≈ 265 px de haut, en-tête du tournoi ≈ 200 px : en 1366×768 on voit 1 terrain entier, en 1920×1080 le 3ᵉ est coupé. | `View/Board.elm`, `index.html` | Grille de terrains côte à côte (ou cartes compactes), en-tête réduit à une ligne sur l'onglet Terrains. |
| G3 | **45 % de la largeur inutilisée en 1920** : `main` limité à 1100 px. La classe `main.wide` existe mais n'est pas appliquée aux Terrains. | `index.html:40-42` | Appliquer `wide` sur Terrains / Prévisionnel / vue publique. |
| G4 | **Vue publique illisible de loin** : texte des matchs 14,4 px, en-têtes 11,5 px. À 5 m il faut au moins ~32 px. | vue `?public=` | Mode « écran » : une colonne par terrain, en cours + suivant en très gros, pas de tableau. |
| G5 | **Petits boutons** : Forfait / Annuler / Repos = 20 px de haut, texte 10,6 px ; libellés « À venir » 10,2 px gris clair. | `View/Board.elm` | ≥ 32 px de haut, texte ≥ 13 px. |
| G6 | **Le bouton OK du score est gris** (style secondaire) alors que c'est l'action principale de l'écran ; champs de score de ~40 px où les flèches mangent les chiffres. | `View/Board.elm` | OK en bouton principal ; champs plus larges sans flèches (`inputmode=numeric`). |
| G7 | **Aucun retour après une action** : score validé, poules lancées → rien ne confirme ; le match disparaît. | global | Message bref (« Score 21-15 enregistré · Annuler »). |
| G8 | **La page saute après un score** : le haut passe sous l'en-tête collant. | onglet Terrains | Garder la position de défilement au rafraîchissement. |
| G9 | **Terrain libre sans explication** : quand le suivant est « au repos », le terrain reste vide avec un petit « Repos » (faille F3). | `View/Board.elm` | Bandeau « Terrain libre : prochain match au repos jusqu'à HHhMM — Démarrer quand même ». |
| G10 | **Le Terrain 3 n'affiche aucun match à venir** alors que 14 matchs attendent (les files du Prévisionnel sont réparties sur T1 et T2). | prévisionnel / `courtQueue` | Vérifier la répartition du planificateur entre terrains. |
| G11 | **Liste des tournois sans recherche, tri ni date** ; il faut défiler pour retrouver un tournoi. | `View/List.elm` | Date, tri par date décroissante, recherche. |

## Détail

| # | Problème | Correction proposée |
|---|---|---|
| D1 | Après « Lancer les poules », on reste sur l'onglet Poules ; « Répartir / Mélanger » restent affichés alors que les poules sont lancées. | Basculer sur Terrains, masquer la répartition. |
| D2 | Le nombre de terrains se règle dans l'onglet Poules alors qu'il existe un onglet Terrains. | Déplacer, ou renommer l'onglet « Poules & terrains ». |
| D3 | Pendant le chargement de l'onglet Terrains, « Refaire les poules » (rouge) apparaît un instant même après le premier score. | Ne rien afficher tant que les données ne sont pas chargées. |
| D4 | L'import de liste ne prend que les noms d'équipe, pas les joueurs. | Accepter « Équipe ; Joueur 1 ; Joueur 2 ». |
| D5 | Lignes d'équipe de 70 px : 10 équipes = défilement, « Suivant : Poules » sous la ligne de flottaison. | Lignes compactes. |
| D6 | En-têtes de la grille de poule tronqués (« LES RAPAC… »). | Initiales ou numéro d'équipe. |
| D7 | Cartes « À venir » : 3 boutons chacune (Démarrer, ▶ T2, ▶ T3) → bruit visuel. | Actions au survol, ou seulement sur la carte « Suivant ». |

## Ce qui marche bien

- Étapes numérotées 1 → 6 : on sait où on en est.
- Le serveur refuse les scores hors règles BWF (le 121-15 tapé par erreur a été retenu).
- File des 3 prochains matchs par terrain avec heure : lisible.
- Vue publique avec QR code et recherche « Ton équipe → tes matchs », rafraîchie toutes les 3 s.

## Ordre conseillé

1. B1 (une ligne de CSS), B2, B3 — avant le prochain tournoi.
2. G1, G6, G7 — saisie des scores plus rapide et plus sûre.
3. G2, G3, G4 — tout voir sur un écran, vue publique pour le mur.
4. Le reste au fil de l'eau.
