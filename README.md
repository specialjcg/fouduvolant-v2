# Fouduvolant

Gestion de tournois de badminton en double, utilisée en conditions réelles par un club.
Inscription des équipes, poules, phase finale, attribution des terrains et suivi des scores en direct.

**En production :** https://fouduvolant.eigenplay.com/

## Fonctionnalités

- **Équipes et poules** : répartition automatique, re-tirage, impression des feuilles de poule (A4 paysage)
- **Matchs de poule** : génération, classements, saisie des scores
- **Phase finale** : tableau à élimination directe, consolante, repêchage des meilleurs 2e/3e
- **Planification** : attribution des terrains libres, déplacement d'un match vers un autre terrain, estimation de fin
- **Tableau de bord** : match en cours avec chrono, pause repos, masquage des matchs joués

## Architecture

| Couche | Choix |
|---|---|
| Backend | Rust, axum, tokio, CQRS + Event Sourcing (`cqrs-es`) |
| Event store | PostgreSQL (`postgres-es`) |
| Frontend | Elm 0.19.1 (MVU) |
| CI / CD | GitHub Actions : clippy `-D warnings`, tests unitaires et d'intégration, build Elm, déploiement automatique sur push `master` |

```
backend/crates/
  domain/   cœur métier pur : agrégats Tournament et Match, classements, génération, bracket, planification
  app/      persistance event-sourcée (PostgreSQL), orchestration
  web/      API HTTP axum, sert le frontend
frontend/   application Elm
docs/       ARCHITECTURE.md
```

Le domaine ne dépend d'aucune I/O : la planification et le bracket sont des fonctions pures, testées unitairement.
Détails dans [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

## Lancer en local

Prérequis : Rust stable, Node.js, PostgreSQL.

```bash
# Base de données (valeur par défaut de DATABASE_URL)
createuser -P fouduvolant        # mot de passe : fouduvolant
createdb -O fouduvolant fouduvolant

# Frontend
cd frontend && npm ci && npm run build

# Backend (port 3000 par défaut)
cd backend
STATIC_DIR=../frontend cargo run -p web
```

Variables d'environnement : `DATABASE_URL`, `PORT`, `STATIC_DIR`, `RUST_LOG`.

## Tests

```bash
cd backend
cargo test                                  # tests unitaires
cargo test -- --ignored --test-threads=1    # tests d'intégration (PostgreSQL requis)
```

## Licence

MIT
