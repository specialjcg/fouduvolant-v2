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

## Failles

| # | Faille | Test | Effet sur le terrain |
|---|---|---|---|
| F1 | **Impossible de fermer un terrain** après la préparation (`ConfigureCourts` réservé au brouillon, pas de retrait) | `a_court_can_be_closed_during_the_pools` (`should_panic` tant que la faille existe) | Un terrain perdu reste dans le dispatch, qui continue d'y envoyer des matchs |
| F2 | **Équipe en retard** : « Annuler » remet le match en attente, mais le dispatch suivant relance **le même match** sur le même terrain | `a_match_pulled_back_for_a_late_team_is_replaced_on_its_court` (`should_panic` tant que la faille existe) | Pas de moyen de dire « passe au suivant, on le jouera plus tard » |
| F3 | **Repos bloquant** : quand tous les matchs en attente concernent des équipes qui viennent de jouer, le dispatch auto les tient « au repos » et laisse **tous** les terrains vides ; rien ne lève le repos tout seul | simulateur (jusqu'à 30 lancements à la main par journée) | L'organisateur doit cliquer « Démarrer » ; en fin de poule, terrains vides tant qu'il ne le fait pas |
| F4 | ~~**Aucune équipe ne peut entrer après la préparation**~~ — **corrigée** (2026-12-18) : pendant les poules, l'organisateur inscrit l'équipe dans la poule de son choix, ses matchs contre chaque équipe de la poule sont ajoutés ; refusé pendant le tableau | `a_late_team_gets_a_match_against_each_team_of_its_pool` | — |
| F5 | ~~**Terrain libre laissé vide**~~ — **corrigée** (2026-12-18) : les terrains libres choisissent leur prochain match avant les terrains occupés | `an_added_court_takes_the_next_waiting_match`, `a_free_court_takes_the_only_waiting_match_before_a_busy_court` | — |

F3 est peut-être voulu (laisser souffler les joueurs) ; à trancher : levée automatique du repos quand aucun terrain ne joue, ou après N minutes.

## Questions ouvertes

- F2 : « Reporter » = renvoyer le match en fin de file, ou le figer jusqu'à ce que l'équipe soit déclarée présente ?
- F1 : un match en cours sur le terrain fermé, on le déplace (choix) ou on le remet en attente ?
