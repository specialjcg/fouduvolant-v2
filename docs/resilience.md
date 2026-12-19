# Imprévus d'une journée de tournoi

2026-12-15 · tests : `backend/crates/app/tests/resilience.rs`

```sh
cd backend
DATABASE_URL=postgresql://fouduvolant:fouduvolant@localhost:5432/fouduvolant \
  cargo test -p app --test resilience -- --ignored
```

Chaque scénario joue une journée complète (poules → tableau → fin) par les mêmes services que l'API, sur la base locale, et vérifie après chaque tour :

- jamais une équipe sur deux terrains, jamais deux matchs sur un terrain ;
- aucun match en cours sans terrain ou sur un terrain inconnu ;
- aucune équipe forfait lancée ni laissée en attente ;
- tout match terminé a un vainqueur, toute case du tableau à deux équipes est jouée ;
- un terrain libre ne propose jamais en premier un match dont une équipe joue encore ;
- la journée va au bout (pas de blocage).

## Ce qui tient

| Scénario | Résultat |
|---|---|
| Journée sans imprévu | OK |
| Forfait avant le premier match | OK |
| Matchs de poule régénérés après un forfait | OK |
| Abandon en plein match : le terrain reprend un match | OK |
| Qualifié qui part entre poules et tableau | OK |
| Équipe qui part pendant le tableau | OK |
| Les deux équipes d'un même match forfait | OK |
| Terrain ajouté pendant le tableau : il prend des matchs de tableau | OK |
| Score de poule corrigé après le tirage | OK |
| 50 journées aléatoires (6–12 équipes, 2–3 poules, 1–4 terrains, forfaits, terrains ajoutés, matchs annulés, corrections) | OK, aucun invariant cassé |
| Journées complètes de 6 à 48 équipes (poules de 6, 2–10 terrains), matchs qui finissent un par un, imprévus au hasard (forfaits, terrain ajouté, match annulé ou reporté, fermeture après le match, correction) — `full_days_from_6_to_48_teams_keep_every_rule`, `SIM_TEAMS=6..12` pour réduire, ~20 min | OK (2026-12-19), aucun blocage ni relance à la main |

## Failles

| # | Faille | Test | Effet sur le terrain |
|---|---|---|---|
| F1 | ~~**Impossible de fermer un terrain**~~ — **corrigée** (2026-12-18) : « ✕ » sur le terrain (poules et tableau, sauf le dernier), avec confirmation ; son match en cours repart en attente en tête de file, le dispatch ne l'utilise plus. « ⏏ Après ce match » (2026-12-19) laisse finir le match en cours : le terrain ne prend plus de match et se ferme quand ce match finit, est reporté ou annulé ; « ↺ Garder » annule | `a_closed_court_hands_its_live_match_back_to_the_queue`, `a_closed_court_receives_no_more_matches`, `a_court_closing_after_its_match_*` | — |
| F2 | ~~**Équipe en retard**~~ — **corrigée** (2026-12-18) : « ⏭ Reporter » libère le terrain et renvoie le match en fin de file ; le terrain prend le suivant (« ↺ Annuler » reste pour un démarrage par erreur) | `a_match_postponed_for_a_late_team_is_replaced_on_its_court`, `postpone_sends_the_match_behind_every_waiting_match` | — |
| F3 | ~~**Repos bloquant**~~ — **corrigée** (2026-12-18) : quand aucun terrain ne joue, le repos est levé et les matchs en attente partent | `rest_is_waived_when_no_court_is_playing`, simulateur (aucun lancement à la main) | — |
| F4 | ~~**Aucune équipe ne peut entrer après la préparation**~~ — **corrigée** (2026-12-18) : pendant les poules, l'organisateur inscrit l'équipe dans la poule de son choix, ses matchs contre chaque équipe de la poule sont ajoutés ; refusé pendant le tableau | `a_late_team_gets_a_match_against_each_team_of_its_pool` | — |
| F5 | ~~**Terrain libre laissé vide**~~ — **corrigée** (2026-12-18) : les terrains libres choisissent leur prochain match avant les terrains occupés | `an_added_court_takes_the_next_waiting_match`, `a_free_court_takes_the_only_waiting_match_before_a_busy_court` | — |
| F6 | ~~**Match impossible proposé sur un terrain libre**~~ — **corrigée** (2026-12-19) : le « Suivant » des Terrains et le Prévisionnel suivaient la file la plus courte sans voir qui joue ; ils reprennent désormais le match choisi par le dispatch | `a_free_court_is_forecast_a_match_it_can_start_now`, contrôle `unplayable_proposals` dans toutes les simulations | — |
