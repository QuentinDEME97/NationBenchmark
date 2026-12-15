# Rust Supply

Simulation économique et démographique d'une nation, en Rust, jour après jour. Des citoyens naissent, travaillent, mangent, se chauffent et meurent. Des entreprises produisent eau, sel, blé, farine, pain, grumes et bois de chauffage. Une banque centrale et une banque prêtent. Des lois écrites en YAML taxent, redistribuent et encadrent.

## Travailler avec l'utilisateur

- Il écrit en français : répondre en français.
- Code simple, facile à lire et à comprendre. Commentaires du code en anglais.
- Les fichiers qu'il lit (lois, configurations de log, documentation) sont en français.
- Quand il dit « on ne code rien », proposer et discuter sans toucher au code.
- Poser la question avant une décision de conception qui change le comportement du monde.

## Commandes

```
cargo run --release -- [fichier de lois] [graine] [fichier de log]
cargo test
cargo fmt
cargo clippy --all-targets
```

Sans argument : `laws/default.yaml`, graine 42, pas de log. Toujours lancer en `--release` : un siècle prend environ 15 secondes. Clippy doit rester sans avertissement.

## Architecture

- `src/main.rs` : les réglages en haut (`YEARS`, `START_CITIZENS`, `CENTRAL_BANK_RATE`, `BANK_RATE`), le tableau annuel et le bilan de fin.
- `src/calendar.rs` : jours, années, hiver, et `Every` (day, week, month, year), partagé par les lois et les logs.
- `src/logs.rs` : les logs CSV. Une configuration YAML donne `every` et `columns`.
- `src/law/` : le moteur des lois.
  - `reading.rs` lit le YAML et vérifie chaque nom ;
  - `schema.rs` donne le vocabulaire : entités, champs, relations, objets, nombres de la nation ;
  - `expr.rs` lit et calcule les formules ;
  - `legislation.rs` applique les lois ;
  - `mod.rs` définit `EntityRef` et le trait `World`.
- `src/world/` : le monde.
  - `nation.rs` : la journée (`run_day`) ;
  - `economy.rs` : entreprises, recettes, prix ;
  - `finance.rs` : banque centrale, banque, dettes, faillites ;
  - `people.rs` : citoyens ;
  - `start.rs` : le jour 0 ;
  - `law_view.rs` : `impl World for Nation`.
- `laws/` : `default.yaml` (la constitution par défaut, huit lois), `none.yaml`, `sans_dividende.yaml`.
- `logs/` : `economie.yaml`. Git ignore les CSV produits.

Une journée (`run_day`) suit cet ordre :

1. marché du travail ;
2. production, achats entre entreprises, pain, puis chauffage ;
3. salaires, intérêts, prix du lendemain et concurrence, remboursements, faillites ;
4. lois, puis intérêts de l'État en fin d'année ;
5. naissances, couples, décès.

## Règles du monde

- **Trois couches.** La physique du monde et les comportements sont en Rust (`src/world/`). Ce qui relève d'une décision politique va dans les lois YAML. « Personne ne travaille pour moins d'un pain » est un comportement ; le salaire minimum est une loi.
- **L'argent ne se crée ni ne se perd.** Seule la banque centrale crée de l'argent (quand elle prête) et en détruit (quand on la rembourse). L'argent total vaut celui du départ, plus le créé, moins le détruit, et des tests le vérifient. Tout nouveau flux déplace de l'argent d'un compte à un autre.
- **Le moteur ne voit le monde qu'à travers le trait `World`.** Pour un nouveau nom utilisable dans les lois, l'ajouter dans `schema.rs`, puis sa valeur dans `law_view.rs`. Il devient aussi une colonne de log.
- **Déterminisme.** Même fichier de lois et même graine donnent la même histoire. Tout le hasard passe par le `StdRng` semé. Ne jamais prendre une décision qui dépend de l'ordre d'itération d'un `HashMap`.
- **Chaque entreprise garde au moins un salarié.** C'est pourquoi la nation part de 60 habitants : à 20, les salaires obligatoires coûtaient autant que tout le pain vendu.
- **Dépendances** : `rand` 0.9, `serde`, `serde-saphyr`. N'en ajouter une que si c'est nécessaire.

## Vérifier un changement

- `cargo fmt`, `cargo clippy --all-targets` sans avertissement, `cargo test` (129 tests, 1 ignoré).
- Les tests chargent les fichiers livrés (`laws/*.yaml`, `logs/economie.yaml`) : les garder valides.
- Un refactor ne doit pas changer l'histoire. Comparer la sortie de `cargo run --release -- laws/default.yaml 42` avant et après : elle doit être identique.
- Juger une expérience sur plusieurs graines (1 à 10, médianes) : une seule graine peut tromper.
- Nommer les tests comme des phrases : `a_company_in_trouble_for_a_year_goes_bankrupt`.

## Documentation

- La Claude Doc « Rust Supply — le langage des lois » décrit le langage des lois, la constitution, la monnaie, le budget, les expériences et les logs, avec une partie pour les développeurs : https://claude.ai/code/artifact/e96ec1eb-386b-46f9-9a07-52f506ee8c37. La mettre à jour quand un nom, une règle, une loi ou un résultat change.
- Le projet claude.ai « Rust Supply » contient les conceptions à venir :
  - `claude/adn-personnalite-bonheur.md` : ADN, personnalité, bonheur, services non vitaux ;
  - `claude/benchmark-electoral.md` : benchmark électoral d'agents IA.

## Points connus

- La banque ne peut pas payer son banquier : l'écart entre ses deux taux ne rapporte pas un salaire.
- Le bûcheron ne peut pas payer son salarié obligatoire près d'un jour sur deux : le prix plancher ne compte que le coût variable.
- Pas d'inflation : le prix maximal du pain de chaque citoyen est fixe, en argent.
- Le plafond d'emprunt suit le salaire. Sans aucune loi, salaires et dettes peuvent s'envoler ensemble.
- Le tableau annuel n'affiche pas l'année où la nation s'éteint. Le log CSV, lui, écrit une dernière ligne.

## Suite prévue

- Prévu : ADN et bonheur, services non vitaux (auberge, bière), puis le processus électoral.
- Pistes discutées, pas encore décidées : spectacles, meubles, chocs (mauvaises récoltes, hivers rudes), forêt qui s'épuise, journal, logement.
