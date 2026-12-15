# Rust Supply — le langage des lois

Dec 12, 2026 · @Quentin DEMÉ

## Vue d'ensemble

Les lois de la nation vivent dans un fichier YAML, hors du code : le moteur les lit au démarrage, les vérifie, puis les applique chaque jour. Changer de lois ne demande pas de recompiler.

La simulation est découpée en trois couches :

| Couche | Ce qu'elle contient | Où |
| --- | --- | --- |
| Le monde | Production, stocks, échanges, monnaie et crédit, naissances, décès, faim, froid | `src/world/` |
| Les comportements | Décisions des individus et des entreprises : prix, embauche, emprunts, salaire en dessous duquel personne ne travaille, famille qui paie le pain des enfants | `src/world/` |
| Les institutions | Ce que l'État impose : salaire minimum, contrat de travail, impôts, TVA, allocations, partage des bénéfices | `laws/*.yaml` |

Le monde fabrique deux choses vitales : le pain (ferme, deux moulins, deux boulangeries, avec le puits et la saline) et le bois de chauffage (bûcheron, scierie). Chaque citoyen achète un pain par jour. De novembre à mars, chaque foyer brûle aussi 15 kg de bois par jour ; un foyer qui n'a pas pu se chauffer a froid, et ce jour-là le risque de mourir de chacun de ses membres est multiplié par cinq.

Chaque entreprise fixe seule son prix, son salaire et ses embauches, et garde au moins un salarié pour la faire tourner. Quand l'argent lui manque, elle emprunte à la banque (voir La monnaie et le crédit). Si elle ne peut toujours pas payer ce qu'elle doit, elle monte son prix de 5 % chaque jour où elle vend.

Deux moulins et deux boulangeries se font concurrence. Chaque acheteur va au moins cher ; des vendeurs à moins de 5 % du moins cher se partagent les acheteurs au hasard. Un vendeur qui n'a eu aucun client un jour où un concurrent a vendu baisse son prix de 1 %.

Le moteur de lois (`src/law/`) ne connaît ni `Citizen` ni `Company` : il ne voit que des entités, des champs et des relations que le monde lui expose (voir la dernière section).

Pour lancer la simulation :

```
cargo run --release                        # lois par défaut : laws/default.yaml
cargo run --release -- laws/none.yaml      # aucune loi
cargo run --release -- mes_lois.yaml       # votre propre fichier
cargo run --release -- laws/sans_dividende.yaml 42 logs/economie.yaml   # avec un log
```

Le deuxième argument est la graine du hasard. Le troisième, facultatif, est un fichier de log : la simulation écrit alors un CSV au fil des jours (voir Enregistrer une simulation).

Les réglages de la simulation sont en haut de `src/main.rs` : la durée (`YEARS`), la population de départ (`START_CITIZENS`, 60) et les deux taux d'intérêt (`CENTRAL_BANK_RATE`, `BANK_RATE`).

## Premier exemple : le salaire minimum

Une loi se lit comme une phrase : « chaque entreprise paie à chacun de ses salariés au moins deux pains par jour ».

```yaml
- law: salaire minimum
  rules:
    - entity: Company
      pays_at_least: price.bread * 2
      to: employees
```

| Ligne | Sens |
| --- | --- |
| `law: salaire minimum` | Le nom de la loi, libre. Il s'affiche au démarrage et dans le bilan final. |
| `rules:` | Les règles de la loi : une ou plusieurs. |
| `entity: Company` | La règle s'applique à chaque entreprise. |
| `pays_at_least: price.bread * 2` | Elle paie au moins deux fois le prix du pain du jour… |
| `to: employees` | … à chacun de ses salariés. |

Le plancher suit le prix du pain, qui change chaque jour. Avec la constitution par défaut (graine 42), le pain vaut 0,55 à l'an 100 et le salaire moyen 1,09 : le plancher est atteint.

`pays_at_least` relève un salaire que l'entreprise verse déjà. `pays: price.bread * 4` dirait autre chose : un versement en plus du salaire, comme une prime.

Pour l'essayer, écrivez la loi dans un fichier et passez-le au programme : `cargo run --release -- mes_lois.yaml`. Seule, cette loi ne suffit pas : sans redistribution, la plupart des habitants meurent de faim dès la première année (voir Expériences).

## Format d'un fichier de lois

Un fichier de lois est une liste YAML : chaque élément est une loi, et les lois s'appliquent dans l'ordre du fichier. Les clés sont en anglais ; les noms, les descriptions et les commentaires (`#`) peuvent être en français.

| Clé d'une loi | Obligatoire | Sens |
| --- | --- | --- |
| `law` | oui | Nom de la loi |
| `description` | non | Texte libre affiché au démarrage ; le moteur ne le lit pas |
| `from_year` | non (1 par défaut) | Première année d'application ; la simulation commence à l'an 1 |
| `until_year` | non | Année d'abrogation : la loi ne s'applique plus à partir de cette année |
| `rules` | oui | Une règle ou plus |

| Clé d'une règle | Obligatoire | Sens |
| --- | --- | --- |
| `entity` | oui | Qui applique la règle : `Citizen`, `Company` ou `State` |
| `makes` | non, avec `entity: Company` | Seulement les entreprises qui fabriquent ce produit : `bread`, ou une liste `[bread, flour]` (voir Entités et champs) |
| `pays`, `pays_at_least`, `cannot` ou `adds_to_price` | une seule | Le verbe, avec son montant ou son action |
| `to` | avec `pays`, `pays_at_least` et `adds_to_price` | À qui l'on paie : une relation |
| `who` | avec `cannot` | Qui l'action interdite viserait : une relation |
| `if` | non | Condition : la règle ne s'applique que si elle est vraie |
| `every` | non, avec `pays` seulement | `day` (par défaut), `week`, `month` (30 jours) ou `year` (365 jours) |

Une loi qui utilise toutes les clés :

```yaml
- law: prime de fin d'année
  description: Les entreprises qui ont de l'argent disponible versent un mois de salaire.
  from_year: 10
  until_year: 20
  rules:
    - entity: Company
      pays: self.wage * 30
      to: employees
      if: self.spare_money > 0
      every: year
```

Elle s'applique des années 10 à 19. Un paiement `every: year` part le dernier jour de chaque année ; `week` et `month` de même, le dernier jour de chaque période. Ajoutée à la constitution par défaut (graine 42), cette prime a versé 2 037 en dix ans.

Une clé inconnue, comme `pay:` au lieu de `pays:`, arrête le chargement (voir Erreurs au chargement).

## Entités et champs

Une formule lit des nombres par leur nom complet. `self.` désigne l'entité de la règle (`entity`) ; `target.` désigne celle qui reçoit le paiement ou que vise l'interdiction (`to` ou `who`).

| Entité | Champ | Valeur |
| --- | --- | --- |
| `Citizen` | `age` | Âge en années |
| `Citizen` | `adult` | 1 à partir de 16 ans, sinon 0 |
| `Citizen` | `savings` | Argent sur son compte |
| `Citizen` | `wage` | Salaire reçu aujourd'hui, 0 s'il n'a pas travaillé |
| `Citizen` | `employed` | 1 s'il a un emploi |
| `Citizen` | `days_employed` | Jours depuis son embauche, 0 sans emploi |
| `Citizen` | `hungry` | 1 si sa réserve de nourriture est tombée sous 27 jours (30 au plus) |
| `Citizen` | `cold` | 1 si son foyer n'a pas pu se chauffer aujourd'hui (en hiver seulement) |
| `Company` | `money` | Argent en banque |
| `Company` | `spare_money` | Argent au-delà de sa réserve : le coût de 60 jours de ventes (un hiver pour la scierie), et au moins 60 jours d'un salaire. La réserve est aussi le plus qu'elle peut emprunter |
| `Company` | `price` | Prix de vente de son produit |
| `Company` | `wage` | Salaire qu'elle propose |
| Company | `debt` | Ce qu'elle doit à la banque (pour la banque : à la banque centrale) |
| `State` | `treasury` | Trésorerie de l'État |
| State | `debt` | Ce que l'État doit à la banque centrale |

Une relation qui part de l'entité sert aussi de nombre : `target.children` compte les enfants mineurs d'un citoyen, `self.employees` les salariés d'une entreprise, et `self.partner` vaut 1 en couple (voir Relations).

Deux familles de noms ne dépendent d'aucune entité :

| Nom | Valeur |
| --- | --- |
| `price.bread`, `price.flour`, `price.wheat`, `price.water`, `price.salt`, `price.logs`, `price.firewood` | Prix du jour fixé par les producteurs (s'ils sont plusieurs, la moyenne de leurs prix, pondérée par ce que chacun compte produire) : le pain à la pièce, l'eau au litre, le reste au kilo (`logs` : les grumes, `firewood` : le bois de chauffage) |
| `nation.population` | Nombre de citoyens |
| `nation.adults`, `nation.children` | Nombre d'adultes, d'enfants |
| `nation.unemployed` | Adultes sans emploi |
| `nation.workers` | Citoyens qui ont un emploi |
| `nation.wage` | Salaire moyen versé ce jour-là à ceux qui travaillent |
| `nation.money` | Tout l'argent de la nation : citoyens, entreprises et État |
| `nation.savings` | L'argent de tous les citoyens |
| `nation.loans` | Ce que les entreprises doivent à la banque |
| `nation.year` | Année en cours, à partir de 1 |
| `nation.winter` | 1 de novembre à mars, sinon 0 |

Les champs oui/non valent 1 ou 0 : `if: target.adult` suffit, et `if: not target.adult` dit l'inverse. Un nom inconnu, ou un champ que l'entité n'a pas, arrête le chargement avec la liste des noms valides.

### Viser certaines entreprises : makes

Une règle `entity: Company` s'applique à toutes les entreprises. `makes` la réserve à celles qui fabriquent l'un des produits nommés, avec les noms de `price.` : `bread`, `flour`, `wheat`, `water`, `salt`, `logs`, `firewood`. Chaque entreprise compte pour son produit principal : la ferme fait du blé, la scierie du bois de chauffage.

```yaml
- law: TVA
  description: 20 % sur le bois de chauffage, 5,5 % sur le pain.
  rules:
    - entity: Company
      makes: firewood
      adds_to_price: self.price * 0.2
      to: State
    - entity: Company
      makes: bread
      adds_to_price: self.price * 0.055
      to: State
```

`makes` prend un produit ou une liste (`[water, salt]`) et ne va qu'avec `entity: Company`. Un produit inconnu arrête le chargement. La constitution par défaut s'en sert pour garder le bois hors du contrat de travail (voir cannot). La banque est une entreprise qui ne fabrique rien : une règle `entity: Company` sans `makes` la vise aussi, aucun `makes` ne la vise.

## Relations

Une relation part d'une entité et mène à d'autres : elle dit qui reçoit (`to`) ou qui est visé (`who`). Elle fixe aussi ce que `target.` désigne.

| Relation | Part de | Mène à | Sens |
| --- | --- | --- | --- |
| `employees` | `Company` | `Citizen` | Ses salariés |
| `employer` | `Citizen` | `Company` | Son employeur, s'il en a un |
| `children` | `Citizen` | `Citizen` | Ses enfants de moins de 16 ans |
| `parents` | `Citizen` | `Citizen` | Ses parents vivants |
| `partner` | `Citizen` | `Citizen` | Son conjoint |
| `citizens` | toute entité | `Citizen` | Tous les citoyens |
| `adults` | toute entité | `Citizen` | Tous les adultes |
| `companies` | toute entité | `Company` | Toutes les entreprises |
| `State` | toute entité | `State` | L'État |

Exemple : chaque adulte verse un pain par jour à chacun de ses parents qui a faim.

```yaml
- law: obligation alimentaire
  rules:
    - entity: Citizen
      pays: price.bread
      to: parents
      if: self.adult and target.hungry
```

`self` est l'enfant adulte qui paie, `target` le parent : la condition lit les deux. Ajoutée à la constitution par défaut (graine 42), cette loi a déplacé 23 154 en 100 ans.

Un payeur ne se paie jamais lui-même : avec `entity: Citizen` et `to: citizens`, chacun paie tous les autres. Une relation qui ne part pas de la bonne entité est refusée au chargement : un `Citizen` n'a pas d'`employees`.

## Verbes

Chaque règle a un seul verbe. Le moteur exécute lui-même `pays`. Le monde consulte les trois autres au moment d'agir : `adds_to_price` quand il vend, `pays_at_least` quand il paie un salaire, `cannot` avant de licencier.

| Verbe | Qui l'applique | Avec | Effet |
| --- | --- | --- | --- |
| `pays: <montant>` | le moteur, chaque soir | `to` | Chaque entité paie le montant à chacune de ses cibles |
| `pays_at_least: <montant>` | le monde, à la paie | `to: employees` | Chaque salarié reçoit au moins ce montant |
| `cannot: fire` | le monde, avant un licenciement | `who: employees` | L'entreprise ne peut pas licencier la cible |
| `adds_to_price: <montant>` | le monde, à chaque vente à un citoyen | `to: State` | L'acheteur paie le montant en plus du prix ; l'État le reçoit |

### pays

Le moteur exécute les `pays` chaque soir, après la paie, ou une fois par période avec `every`. Le montant est calculé pour chaque cible ; un montant négatif ne déplace rien.

```yaml
- law: impôt sur le revenu
  rules:
    - entity: Citizen
      pays: self.wage * 0.2
      to: State
```

Un payeur qui ne peut pas tout payer verse à chaque cible la même part de ce qu'il lui doit. Une entreprise qui doit 40 à deux salariés et n'a que 50 en verse 25 à chacun. L'État, lui, emprunte d'abord ce qui lui manque à la banque centrale (voir La monnaie et le crédit).

### pays\_at\_least

Un plancher sur un paiement que le monde fait déjà. Seuls les salaires en ont : `entity: Company` et `to: employees`. Chaque salarié reçoit le plus haut des planchers qui le concernent, ou le salaire de l'entreprise s'il est plus haut.

```yaml
- law: salaire des anciens
  rules:
    - entity: Company
      pays_at_least: price.bread * 3
      to: employees
      if: target.days_employed >= 365
```

Seuls les salariés présents depuis un an touchent trois pains ; les autres gardent le salaire de l'entreprise. Le salaire qu'affiche une entreprise monte au plancher commun à tous ses salariés : le salaire minimum le relève, cette loi non.

### cannot

Une interdiction que le monde vérifie avant d'agir. Une seule action existe : `fire` (licencier), avec `entity: Company` et `who: employees`.

```yaml
- law: contrat de travail
  rules:
    - entity: Company
      makes: [water, salt, wheat, flour, bread]
      cannot: fire
      who: employees
      if: target.days_employed < 30
```

Une entreprise licencie d'abord les derniers embauchés ; un salarié protégé est sauté et l'entreprise passe au suivant. La loi interdit le licenciement, pas la faillite : un salarié que l'entreprise ne peut plus payer, même en empruntant, part de lui-même, et l'entreprise se retrouve en difficulté (voir La monnaie et le crédit).

`makes` garde le bois hors de la loi (voir Entités et champs). Le bûcheron et la scierie ne travaillent que quelques jours par an : avec un contrat de 30 jours, ils paieraient des salariés inoccupés. Ils y survivent en empruntant (voir Expériences), mais la constitution par défaut les en dispense.

### adds\_to\_price

Une taxe que l'acheteur paie en plus du prix, à chaque vente à un citoyen : une TVA. Seules les ventes des entreprises en ont : `entity: Company` et `to: State`.

```yaml
- law: TVA
  rules:
    - entity: Company
      adds_to_price: self.price * 0.2
      to: State
```

Le citoyen paie le prix plus la taxe, et c'est ce total qu'il compare au prix qu'il accepte. L'entreprise garde son prix, l'État reçoit la taxe. Les ventes entre entreprises ne sont pas taxées : comme une vraie TVA, elle est déductible et ne pèse que sur les citoyens.

La taxe est calculée une fois par jour et par produit, avant les ventes ; plusieurs règles s'additionnent. Ajoutée à la constitution par défaut (graine 42), une TVA à 20 % rapporte 188 126 en 100 ans, et les allocations familiales passent de 28 % à 93 % de ce qui leur est dû (voir Le budget de l'État).

## Expressions

Les montants (`pays`, `pays_at_least`) et les conditions (`if`) sont des formules. Elles ne manipulent que des nombres : une condition vraie vaut 1, fausse 0.

| Élément | S'écrit | Exemple |
| --- | --- | --- |
| Nombre | chiffres, point décimal | `2`, `0.5` |
| Variable | `self.`, `target.`, `price.` ou `nation.` suivi d'un nom | `self.wage`, `price.bread` |
| Calcul | `+ - * /` et parenthèses | `(self.savings - 100) * 0.01` |
| Comparaison | `< <= > >= == !=` | `target.age < 16` |
| Logique | `and`, `or`, `not` | `target.hungry and target.savings < price.bread` |
| Fonction | `min(…)` ou `max(…)`, deux arguments ou plus | `max(0, self.savings - 100)` |

Les formes `&&`, `||` et `!` sont acceptées aussi. Priorités, de la plus forte à la plus faible : parenthèses, moins unaire, `*` et `/`, `+` et `-`, comparaisons, `not`, `and`, `or`. Ainsi `1 + 2 * 3` vaut 7, et `not target.adult and target.hungry` se lit `(not target.adult) and target.hungry`.

Cas particuliers :

- Une division par zéro donne 0 : `self.spare_money * 0.1 / nation.adults` ne plante pas s'il n'y a plus d'adultes.
- Un montant négatif ne paie rien. Dans l'impôt sur la fortune, la condition `if` sert donc surtout à la lecture : sans elle, ceux sous le seuil paieraient 0.
- Une condition se multiplie comme un nombre : `self.wage * 0.2 * (self.age >= 18)` ne taxe que les majeurs.
- Le séparateur décimal est le point : `0,2` est refusé, et le message le dit.
- En YAML, une valeur qui commence par `!` est un « tag » : écrivez `if: not target.adult`, ou mettez la formule entre guillemets.

Chaque nom est vérifié au chargement, avant le premier jour : une formule ne peut pas lire un champ qui n'existe pas.

## Une journée du moteur

*Diagram: Les lois agissent à quatre moments de la journée (une journée · 5 étapes, 4 moments où les lois agissent)*

Le monde consulte `cannot`, `adds_to_price` et `pays_at_least` au moment d'agir ; le moteur exécute lui-même les `pays`, le soir, après la paie. Un impôt sur `self.wage` voit donc le salaire du jour, et la TVA de la journée est déjà dans la trésorerie.

Pour chaque règle `pays`, le moteur prend les payeurs un par un :

1. il calcule ce que le payeur doit à chaque cible qui remplit la condition, avant de bouger le moindre sou ;
2. si le total dépasse son solde, l'État emprunte ce qui manque, et un autre payeur donne à chaque cible la même part de son dû ;
3. il fait les virements.

Les lois passent dans l'ordre du fichier. Dans la constitution par défaut, les impôts viennent avant les aides : l'État dépense le soir même ce qu'il vient de percevoir.

Un virement ne dépasse jamais le solde du payeur. Seule la banque centrale crée de l'argent, quand elle prête, et en détruit, quand on la rembourse. Le bilan de fin de partie le montre (`Money: 11000.00 at the start, 28183.86 at the end (63644.72 lent by the central bank, 46460.87 paid back to it)`), et un mort sans héritier lègue son argent à l'État.

## Erreurs au chargement

Le fichier est vérifié en entier avant le premier jour. À la première erreur, le programme affiche un message et s'arrête avec le code 1 : aucune simulation ne tourne avec une loi mal écrite.

Le message donne le fichier, le nom de la loi et le numéro de la règle, compté à partir de 1. Les erreurs de YAML montrent la ligne et la colonne. Messages réels, obtenus avec `cargo run --release -- mes_lois.yaml` :

**Clé inconnue** : `pay:` au lieu de `pays:`

```
mes_lois.yaml: error: line 4 column 7: unknown field `pay`, expected one of `entity`, `makes`, `pays`, `pays_at_least`, `cannot`, `adds_to_price`, `to`, `who`, `if`, `every`
 --> <input>:4:7
  |
2 |   rules:
3 |     - entity: Citizen
4 |       pay: self.wage * 0.2
  |       ^ unknown field `pay`, expected one of `entity`, `makes`, `pays`, `pays_at_least`, `cannot`, `adds_to_price`, `to`, `who`, `if`, `every`
5 |       to: State
```

**Entité mal orthographiée** : `entity: Compagny`

```
mes_lois.yaml: law "salaire minimum", rule 1: unknown entity `Compagny` (known: Citizen, Company, State)
```

**Champ qui n'existe pas** : `if: target.salary > 3`

```
mes_lois.yaml: law "prime", rule 1: in `if: target.salary > 3`: a Citizen has no `salary` (it has: age, adult, savings, wage, employed, days_employed, hungry, cold, employer, children, parents, partner)
```

**Relation qui ne part pas de l'entité** : `entity: Citizen` avec `to: employees`

```
mes_lois.yaml: law "impôt sur le revenu", rule 1: a Citizen has no `employees`: only a Company has
```

**Produit inconnu** : `makes: bred`

```
mes_lois.yaml: law "TVA réduite", rule 1: unknown item `bred` in makes (known: bread, flour, wheat, water, salt, logs, firewood)
```

**Formule mal écrite** : `pays_at_least: price.bread * * 2`

```
mes_lois.yaml: law "salaire minimum", rule 1: in `pays_at_least: price.bread * * 2`: unexpected `*` at character 15
```

**Virgule décimale** : `pays: self.wage * 0,2`

```
mes_lois.yaml: law "impôt sur le revenu", rule 1: in `pays: self.wage * 0,2`: unexpected `,` at character 14 (decimals take a dot: 0.2, not 0,2)
```

**`!` en tête de formule** : `if: !target.adult`

```
mes_lois.yaml: line 6: YAML reads a value starting with `!` as a tag. Write `not` instead of `!`, or put the formula in quotes
```

**Mauvaise indentation** : `to: State` décalé de deux espaces vers la gauche

```
mes_lois.yaml: error: line 5 column 5: while parsing a block collection, did not find expected '-' indicator
 --> <input>:5:5
  |
3 |     - entity: Citizen
4 |       pays: self.wage * 0.2
5 |     to: State
  |     ^ while parsing a block collection, did not find expected '-' indicator
```

D'autres règles sont vérifiées de la même façon : un seul verbe par règle, `to` ou `who` selon le verbe, `every` seulement avec `pays`, `makes` seulement avec `entity: Company` et au moins un produit, `until_year` après `from_year`.

## La constitution par défaut

`laws/default.yaml` contient huit lois. Avec elles, les graines 1 à 10 passent toutes les 100 ans : partie de 60 habitants, la nation en compte de 175 à 352 à l'an 100, 286,5 en médiane.

| Loi | Ce qu'elle fait | Argent déplacé en 100 ans (graine 42) |
| --- | --- | --- |
| dividende national | Chaque entreprise verse 10 % de son argent disponible par jour, à parts égales entre tous les citoyens, enfants compris | 2 278 407 |
| salaire minimum | Un jour de travail vaut au moins deux pains | — (plancher) |
| contrat de travail | Pas de licenciement avant 30 jours, sauf chez le bûcheron et à la scierie | — (interdiction) |
| impôt sur le revenu | 20 % du salaire du jour, versés à l'État | 212 800 |
| impôt sur la fortune | 1 % par jour de l'épargne au-delà de 100 pains | 1 648 939 |
| aide alimentaire | Deux pains à qui a faim et n'a plus de quoi en acheter | 33 450 |
| allocations familiales | Un pain par jour à chaque enfant, sur son propre compte | 1 389 319 |
| revenu universel | L'État reverse 5 % de sa trésorerie par jour, à parts égales | 489 074 |

Faire du pain et couper du bois demande peu de travail : à l'an 100 (graine 42), 49 salariés font vivre 295 habitants, dont 137 enfants. La plupart des adultes vivent donc des dividendes et des aides ; sans elles, la plupart des habitants meurent de faim dès la première année (voir Expériences).

L'argent déplacé dépasse de loin les 11 000 en circulation au départ, car le même argent tourne chaque jour. Le total ne change que par la banque centrale : 11 000 au premier jour, 28 184 au dernier (voir La monnaie et le crédit).

Le programme affiche une ligne par an. Début et fin de la graine 42 :

```
Year | Pop | Births | Deaths | Starved | Cold | Workers | Wage | Bread | Flour | Wheat |  Wood | Treasury |  Money |   Debt |  Loans
   1 |  59 |      0 |      1 |       0 |    0 |      18 | 1.99 |  0.96 |  0.77 |  0.50 | 0.016 |      599 |  11440 |      0 |    322
   2 |  64 |      5 |      0 |       0 |    0 |      18 | 1.99 |  1.00 |  0.77 |  0.49 | 0.009 |      573 |  12100 |      0 |   1004
   3 |  69 |      7 |      2 |       0 |    0 |      14 | 2.09 |  1.03 |  0.80 |  0.52 | 0.009 |      324 |  12406 |      0 |   1336
  98 | 294 |     15 |     12 |       0 |    0 |      48 | 1.10 |  0.56 |  0.42 |  0.27 | 0.005 |        0 |  27476 |  19841 |    269
  99 | 295 |     15 |     14 |       0 |    0 |      50 | 1.11 |  0.55 |  0.43 |  0.27 | 0.005 |        0 |  27784 |  20559 |    269
 100 | 295 |     12 |     12 |       0 |    0 |      49 | 1.09 |  0.55 |  0.42 |  0.27 | 0.005 |        0 |  28184 |  21429 |    219
```

`Starved` compte les morts de faim, `Cold` les morts un jour de froid, `Wood` le prix d'un kilo de bois de chauffage. `Wage` est le salaire moyen versé le dernier jour de l'année, `Treasury` la trésorerie de l'État ce soir-là, `Money` l'argent de toute la nation, `Debt` la dette de l'État et `Loans` ce que les entreprises doivent à la banque. Le salaire reste à deux fois le prix du pain : le salaire minimum joue à plein. Sur le siècle, la graine 42 compte 809 naissances, aucun mort de faim et 5 morts de froid.

## La monnaie et le crédit

*Diagram: Tout argent nouveau vient d’un prêt de la banque centrale (la monnaie · banque centrale, État, banque, entreprises)*

Seule la banque centrale crée de l'argent : elle le crée quand elle prête, et le détruit quand on la rembourse, intérêts compris. Elle prête à l'État et à la banque, à 2 % par an ; la banque prête aux autres entreprises à 5 %. Les deux taux se règlent en haut de `src/main.rs` (`CENTRAL_BANK_RATE`, `BANK_RATE`).

### Les entreprises empruntent à la banque

Une entreprise emprunte quand son argent ne suffit pas à payer un salaire ou ses matières. Sa dette ne dépasse jamais sa réserve (voir `spare_money`) : au-delà, elle ne paie pas. La banque est elle-même une entreprise : elle emprunte à la banque centrale chaque somme qu'elle prête.

Chaque soir, l'entreprise paie un jour d'intérêts ; ce qu'elle ne peut pas payer s'ajoute à sa dette. Puis, avant les lois, elle rembourse ce qu'elle peut sur son argent disponible : la dette passe avant le dividende. La banque transmet aussitôt l'argent remboursé à la banque centrale, où il disparaît.

### En difficulté, puis en faillite

Une entreprise est en difficulté le jour où elle n'a pas pu payer un salaire ou ses intérêts, et tant que sa dette atteint sa réserve. En difficulté, elle monte son prix de 5 % chaque jour où elle vend ; seule la concurrence peut alors le faire baisser. Après 365 jours de difficulté d'affilée, elle fait faillite : sa dette est effacée, et la banque centrale efface la dette de la banque pour ce prêt. L'argent prêté reste dans la nation, et l'entreprise repart sans dette, avec ses salariés et ses stocks. Dans la graine 42, 8 faillites effacent 3 449 de dettes en 100 ans.

### L'État fait rouler sa dette

Quand sa trésorerie ne suffit pas à payer une règle `pays`, l'État emprunte ce qui manque à la banque centrale, sans plafond. Il ne rembourse jamais : un vrai État emprunte de nouveau pour rembourser un prêt arrivé à échéance, et la simulation garde simplement la dette. L'État paie seulement les intérêts, le dernier jour de l'année ; quand sa trésorerie ne suffit pas, il les emprunte aussi. Dans la graine 42, il emprunte pour la première fois l'an 43 et doit 21 429 à l'an 100 (voir Le budget de l'État).

`self.debt` lit ce qu'une entreprise doit à la banque, ou ce que doit l'État. Une loi peut ainsi freiner la dette : ici, les allocations s'arrêtent tant que l'État doit 5 000 ou plus.

```yaml
- law: allocations familiales
  rules:
    - entity: State
      pays: price.bread
      to: citizens
      if: not target.adult and self.debt < 5000
```

Dans la graine 42, la dette s'arrête à 5 003 au lieu de 21 429. Mais les allocations versent 44 % de moins, et 15 citoyens meurent de faim, contre aucun.

### Une banque qui ne paie pas son banquier

La banque gagne trois points sur ce que les entreprises lui doivent : de 41 à 1 336 selon les années dans la graine 42, soit 40 par an au mieux. Un salaire coûte de 390 à 760 par an. La banque n'a donc jamais de quoi payer son banquier : elle l'embauche chaque matin, et il repart impayé chaque soir. Pour qu'elle vive, il faudrait qu'elle prête bien plus, par exemple à l'État, ou que ses taux suivent ses coûts comme les prix des autres entreprises.

## Le budget de l'État

L'État n'a pas d'argent magique, mais il peut emprunter. Il part de 0 et reçoit ce que les lois lui versent, plus l'argent des morts sans héritier. Quand cela ne suffit pas, il emprunte à la banque centrale (voir La monnaie et le crédit) : sa trésorerie ne passe jamais sous zéro, et chaque loi est payée en entier.

L'ordre du fichier compte encore : l'État dépense le soir même ce que les impôts viennent de lui verser, et n'emprunte que ce qui manque ensuite. Une loi qui ne prend qu'une part de la trésorerie, comme le revenu universel (5 % par jour), ne le fait jamais emprunter.

Le budget de la graine 42 sur 100 ans, avec la constitution par défaut :

| Poste | Montant |
| --- | --- |
| Impôt sur le revenu | 212 800 |
| Impôt sur la fortune | 1 648 939 |
| Héritages sans héritier | 35 647 |
| Recettes | 1 897 386 |
| Emprunts | 21 429 |
| Aide alimentaire | 33 450 |
| Allocations familiales | 1 389 319 |
| Revenu universel | 489 074 |
| Intérêts de la dette | 6 972 |
| Dépenses, intérêts compris | 1 918 815 |

Recettes et emprunts paient exactement les dépenses : la trésorerie finit à 0. L'État emprunte pour la première fois l'an 43, et 21 090 des 21 429 empruntés le sont après l'an 50, quand la nation passe de 130 à 295 habitants.

Les intérêts restent modestes, car l'essentiel de la dette arrive tard : 6 972 en 100 ans. À 2 % par an, une dette de 21 429 coûte 429 par an.

Une TVA à 20 % (voir Verbes) change ce budget. Dans la graine 42, elle rapporte 424 640 en 100 ans, et l'État n'emprunte jamais. Sur les graines 1 à 10, sa dette médiane à l'an 100 tombe de 25 458 à 9 756. La graine 42 finit pourtant à 114 habitants au lieu de 295, car il s'y forme moins de couples ; les graines 1 à 10 ne montrent pas cet écart (293 en médiane, contre 286,5).

Mais la TVA ouvre un trou dans l'aide alimentaire, dont la condition compare l'épargne au prix hors taxe. Un citoyen affamé qui a de quoi payer le prix, mais pas la taxe, ne reçoit rien et ne peut rien acheter : 67 morts de faim sur les graines 1 à 10. Avec `if: target.hungry and target.savings < price.bread * 1.2`, il n'y en a plus aucun, et la dette médiane tombe à 4 393.

L'État tient donc toutes ses promesses, mais sa dette grandit tant que ses recettes ne suivent pas. Pour la contenir, il lui faut plus de recettes, comme la TVA, ou des lois qui lisent `self.debt` (voir La monnaie et le crédit).

## Expériences

Changer une loi ne demande qu'un fichier : copiez `laws/default.yaml`, modifiez-le, puis lancez `cargo run --release -- mon_fichier.yaml 7`. Le second argument est la graine du hasard : même fichier et même graine donnent la même histoire.

Résultats sur les graines 1 à 10, 100 ans chacune :

| Variante | En vie à l'an 100 | Population à l'an 100 (médiane) | Morts de faim | Morts de froid | Dette de l'État à l'an 100 (médiane) |
| --- | --- | --- | --- | --- | --- |
| Constitution par défaut | 10 sur 10 | 286,5 | 0 | 91 | 25 458 |
| Aucune loi (`laws/none.yaml`) | 0 sur 10 | 0 | 519 | 5 | — |
| Sans revenu universel | 10 sur 10 | 165 | 0 | 127 | 1 812 |
| Revenu universel abrogé à l'an 50 | 10 sur 10 | 253 | 0 | 84 | 19 280 |
| Impôt sur la fortune à 0,1 % au lieu de 1 % | 10 sur 10 | 313,5 | 0 | 74 | 236 796 |
| Dividende réservé aux adultes | 10 sur 10 | 365 | 0 | 0 | 53 852 |
| Sans aide alimentaire | 10 sur 10 | 104,5 | 1 216 | 42 | 1 341 |
| Sans allocations familiales | 10 sur 10 | 247 | 451 | 87 | 802 |
| Contrat de 30 jours dans toutes les entreprises | 10 sur 10 | 288 | 0 | 91 | 22 513 |
| Contrat seulement au-delà de deux salariés | 10 sur 10 | 295,5 | 0 | 74 | 22 800 |
| Sans contrat de travail | 10 sur 10 | 335 | 0 | 89 | 31 394 |
| Sans salaire minimum | 10 sur 10 | 338 | 0 | 38 | 30 068 |
| Avec une TVA à 20 % | 10 sur 10 | 293 | 67 | 96 | 9 756 |
| TVA à 20 %, aide alimentaire taxe comprise | 10 sur 10 | 238,5 | 0 | 82 | 4 393 |
| Avec une TVA à 5,5 % | 10 sur 10 | 283,5 | 0 | 64 | 21 025 |
| TVA à 5,5 % sur le pain et 20 % sur le bois (`makes`) | 10 sur 10 | 280,5 | 0 | 95 | 22 376 |
| Avec une aide au chauffage | 10 sur 10 | 315 | 0 | 83 | 30 656 |
| Sans dividende national (`laws/sans_dividende.yaml`) | 9 sur 10 | 41 | 84 | 223 | 2 697 146 |

Dix graines, c'est peu : d'une graine à l'autre, la population à l'an 100 varie du simple au double (de 175 à 352 avec la constitution par défaut). Un écart de médiane de quelques dizaines d'habitants peut donc venir du hasard. Les écarts nets du tableau :

**Sans aucune loi, les entreprises gardent leurs bénéfices.** L'argent quitte les citoyens en quelques mois, et la plupart meurent de faim la première année. Les derniers, surtout des salariés payés à crédit, s'éteignent entre les jours 1 390 et 4 276.

**Le revenu universel empêche l'État de thésauriser.** Sans lui, l'argent des impôts dort dans la trésorerie, qui monte jusqu'à 30 685 selon les graines. La population médiane tombe à 165, et les faillites passent de 56 à 151 sur les dix graines.

**L'impôt sur la fortune finance les aides.** À 0,1 % au lieu de 1 %, il n'y suffit plus : la dette médiane de l'État monte à 236 796, plus de neuf fois celle de la constitution par défaut.

**Réservé aux adultes, le dividende supprime les morts de froid** : aucune, contre 91, et la population médiane monte à 365 ; la cause reste à chercher. La dette de l'État, elle, double : 53 852 en médiane.

**L'aide alimentaire et les allocations nourrissent ceux qui n'ont rien.** Sans la première, 1 216 citoyens meurent de faim, et 451 sans les secondes. Ce sont aussi elles qui font emprunter l'État : sans l'une ou l'autre, sa dette médiane tombe sous 1 400.

**Un contrat de 30 jours dans toutes les entreprises ne tue plus.** Le bûcheron et la scierie empruntent pour payer leurs salariés inoccupés. Les 10 nations passent le siècle, avec une médiane de 288, comme la constitution par défaut. Épargner les entreprises de deux salariés ou moins donne 295,5.

**Le salaire minimum a un coût.** Sans lui, les morts de froid tombent de 91 à 38, et la médiane monte à 338. Quand une cinquantaine de salariés font vivre tous les autres, l'argent qui ne va pas aux salaires part en dividendes, que tout le monde touche.

**Le crédit n'efface pas toutes les difficultés.** La ferme paie ses ouvriers d'octobre à juillet, mais ne vend son blé qu'au fil de l'année, et sa réserve borne ce qu'elle peut emprunter. Dans la graine 42, elle manque encore de quoi payer ses ouvriers 1 458 jours en 100 ans, presque tous de février à juillet. Le bûcheron va plus mal : il ne travaille que quelques jours par an mais garde toujours un salarié, et ne peut pas le payer 16 919 jours sur 36 500.

**Un prix monté ne redescend pas toujours.** Sans concurrent, seul un stock qui déborde fait baisser un prix : en 100 ans (graine 42), le sel passe de 0,40 à 4,59 le kilo et l'eau de 0,01 à 0,15 le litre. Le pain et la farine, qui ont chacun deux vendeurs, finissent à 0,55 et 0,42.

**La TVA à 20 % divise par 2,6 la dette médiane de l'État**, mais laisse 67 morts de faim, par le trou qu'elle ouvre dans l'aide alimentaire (voir Le budget de l'État). Une fois le trou comblé, il n'y en a plus aucun. La TVA réduite sur le pain de l'exemple de `makes` ne change presque rien à la dette (22 376).

**Sans dividende, l'argent s'entasse dans les boulangeries.** Les entreprises gardent leurs bénéfices, et les citoyens n'ont presque plus d'argent dès la première année. L'État emprunte pour l'aide alimentaire, et cet argent finit dans les caisses des boulangeries : en médiane, elles détiennent 87 % de tout l'argent à l'an 100, et l'État doit 2,7 millions. Sans épargne, peu de couples se forment, et la population médiane tombe à 41. Le log de la graine 42 montre le détail (voir Enregistrer une simulation).

### Abroger ou introduire une loi en cours de route

`until_year` abroge une loi, `from_year` la fait entrer en vigueur plus tard. La variante « abrogé à l'an 50 » du tableau ne change qu'une ligne :

```yaml
- law: revenu universel
  until_year: 50
  rules:
    - entity: State
      pays: self.treasury * 0.05 / nation.population
      to: citizens
```

Dès l'an 50, la trésorerie grossit de nouveau, jusqu'à 3 523 selon les graines, et la population médiane tombe à 253.

### Comparer plusieurs graines

Une nation peut survivre par chance. Pour juger une loi, lancez-la sur plusieurs graines :

```sh
for seed in 1 2 3 4 5 6 7 8 9 10; do
  cargo run --release -q -- mon_fichier.yaml $seed | grep -E "died out|^Population"
done
```

Chaque graine affiche une ligne : la population finale, ou le jour où la nation s'est éteinte. Un siècle prend environ quinze secondes.

## Enregistrer une simulation

Un fichier de log fait écrire un CSV pendant la simulation : une ligne par période, avec les colonnes choisies. Il se passe en troisième argument, après la graine. Par exemple, ce fichier `logs/exemple.yaml` :

```yaml
every: month
columns:
  - nation.population
  - births
  - starved
  - price.bread
  - nation.savings
  - State.debt
  - bakery A.money
  - law.aide alimentaire
```

Avec `cargo run --release -- laws/sans_dividende.yaml 42 logs/exemple.yaml`, il écrit `logs/exemple_sans_dividende_42.csv` :

```
year,day,nation.population,births,starved,price.bread,nation.savings,State.debt,bakery A.money,law.aide alimentaire
1,30,60,0,0,0.9873,4326.0165,0,1017.7021,0
1,60,60,0,0,0.995,2641.0341,0,1546.9744,0
1,90,60,0,0,0.9183,1386.4312,64.548,1994.0014,205.2131
…
100,36500,22,0,0,1.0561,678.0328,1812949.1321,230047.4334,95.4051
```

`every` marche comme dans les lois : une ligne le dernier jour de chaque jour, semaine, mois de 30 jours ou année. Sans `every`, une ligne par jour. Le CSV s'écrit à côté du fichier de log, au nom du log, des lois et de la graine. Ses deux premières colonnes sont `year` et `day`, le jour compté depuis le début. Quand la simulation s'arrête au milieu d'une période, une dernière ligne couvre les jours restants : ici les 20 jours après le jour 36 480, ou les derniers jours d'une nation qui s'éteint.

| Colonne | Ce qu'elle donne |
| --- | --- |
| `nation.<nom>` | Un nombre de la nation, comme dans les lois (voir Entités et champs) |
| `price.<objet>` | Le prix d'un objet ce jour-là |
| `State.treasury`, `State.debt` | La trésorerie et la dette de l'État |
| `<entreprise>.<nom>` | Ce que `self.<nom>` donne dans une règle sur cette entreprise : `bakery A.price`, `farm.employees` |
| `births`, `deaths`, `starved`, `cold`, `couples` | Combien depuis la ligne précédente |
| `law.<nom de la loi>` | L'argent que la loi a déplacé depuis la ligne précédente |

Les entreprises s'appellent well, salt works, farm, mill A, mill B, bakery A, bakery B, woodcutter, sawmill et bank. Un nom inconnu arrête le programme avant la simulation, avec la liste des noms possibles. Seule exception : une colonne `law.` qui nomme une loi absente du fichier de lois reste à 0, avec un avertissement. Le même fichier de log sert ainsi pour la constitution par défaut et pour `laws/sans_dividende.yaml`.

### Exemple : sans dividende

`logs/economie.yaml`, livré avec le code, suit chaque mois la population, l'argent de chacun et ce que déplace chaque loi. Sur la graine 42, sans le dividende national, comparé à la constitution par défaut :

| À la fin de | Population | Épargne des citoyens | Argent des boulangeries | Dette de l'État |
| --- | --- | --- | --- | --- |
| l'an 1 | 60 | 1 334 | 10 606 | 6 679 |
| l'an 10 | 65 | 1 206 | 77 953 | 81 051 |
| l'an 30 | 57 | 847 | 230 366 | 329 350 |
| l'an 50 | 34 | 770 | 314 747 | 582 465 |
| l'an 100 | 22 | 678 | 455 840 | 1 812 949 |
| l'an 100, avec dividende | 295 | 19 681 | 4 497 | 21 429 |

Sans dividende, l'épargne des citoyens tombe de 4 326 au premier mois à 1 386 au troisième. L'État commence alors à emprunter pour l'aide alimentaire, les affamés achètent leur pain avec cet argent, et les boulangeries le gardent. Faute d'épargne, peu de couples se forment : 135 naissances en 100 ans, contre 809 avec le dividende.

## Pour les développeurs

*Diagram: Le moteur ne voit le monde qu’à travers le trait World (architecture · le moteur, le monde et le trait World entre les deux)*

Le moteur (`src/law/`) ne dépend pas du monde : il définit le trait `World`, et `src/world/law_view.rs` l'implémente pour `Nation`. Les tests de `legislation.rs` font d'ailleurs tourner le moteur sur un petit monde d'essai, `TestWorld`.

```rust
pub trait World {
    fn day(&self) -> Day;
    fn all(&self, kind: EntityKind) -> Vec<EntityRef>;
    fn related(&self, from: EntityRef, relation: Relation) -> Vec<EntityRef>;
    fn field(&self, of: EntityRef, name: &str) -> f64;
    fn price(&self, item: &str) -> f64;
    fn nation(&self, name: &str) -> f64;
    fn makes(&self, of: EntityRef) -> Option<String>;
    fn balance(&self, of: EntityRef) -> f64;
    fn transfer(&mut self, from: EntityRef, to: EntityRef, amount: f64) -> f64;
    fn borrow(&mut self, who: EntityRef, amount: f64) -> f64;
}
```

Un nom du langage vit à deux endroits : `schema.rs` le déclare, pour que le chargement le vérifie ; `law_view.rs` donne sa valeur.

### Ajouter un champ

Exemple : `pregnant`, qui vaut 1 pour une citoyenne enceinte. Dans `src/law/schema.rs`, ajoutez le nom aux champs de l'entité :

```rust
EntityKind::Citizen => &[
    "age",
    "adult",
    "savings",
    "wage",
    "employed",
    "days_employed",
    "hungry",
    "cold",
    "pregnant",
],
```

Puis, dans `citizen_field` de `src/world/law_view.rs`, donnez sa valeur :

```rust
"pregnant" => truth(citizen.pregnancy.is_some()),
```

Une loi peut alors s'en servir :

```yaml
- law: aide aux futures mères
  rules:
    - entity: State
      pays: price.bread
      to: citizens
      if: target.pregnant
```

Ajoutée à la constitution par défaut (graine 42), cette loi a versé 170 609 en 100 ans, et la nation compte 361 habitants à l'an 100 au lieu de 295.

### Ajouter un prix ou un nombre de la nation

Pour `price.<objet>`, ajoutez le nom à `ITEMS` dans `schema.rs` ; le monde le retrouve dans la liste des objets de `economy.rs`, et un objet qu'aucune entreprise ne produit vaut 0. Le même nom sert alors dans `makes`. Pour `nation.<nom>`, ajoutez-le à `NATION_FIELDS`, puis une ligne dans `nation()` de `law_view.rs`. Les deux servent aussi de colonnes dans un log.

### Ajouter une relation

Dans `schema.rs`, ajoutez une variante à `Relation` et complétez `ALL`, `name()`, `starts_from()` et `target_kind()`. Dans `law_view.rs`, ajoutez son cas dans `related()`, sur le modèle de `Parents`. Elle sert alors dans `to`, dans `who`, et comme nombre (`target.<relation>`).

### Ajouter une action à interdire

Dans `schema.rs`, ajoutez une variante à `Action`, avec `name()`, `actor()` et `targets()`. Dans le monde, demandez la permission juste avant d'agir, comme `labor_market` le fait pour licencier :

```rust
if legislation.allows(self, EntityRef::Company(c), Action::Fire, worker) {
```

### Ajouter un verbe ou une entité

Un verbe touche trois endroits : sa clé dans `RuleText` et ses vérifications dans `check_rule` (`reading.rs`), une variante de `Verb` (`legislation.rs`), et l'endroit où il s'applique, dans le moteur ou dans le monde. Une entité ajoute une variante à `EntityKind` et à `EntityRef`, puis ses cas dans `all`, `field`, `balance`, `transfer` et `borrow` (0 si elle ne peut pas emprunter).

### Tests

`cargo test` lance 129 tests : formules, lecture des fichiers de lois et de logs, messages d'erreur, moteur sur `TestWorld`, lois appliquées à la nation, prêts, intérêts et faillites, concurrence, lignes du CSV, et argent compté sur trois ans, avec et sans lois : l'argent total vaut toujours celui du départ, plus ce que la banque centrale a créé, moins ce qu'elle a détruit. Des tests chargent les fichiers livrés (`laws/default.yaml`, `laws/none.yaml`, `laws/sans_dividende.yaml`, `logs/economie.yaml`) : un fichier cassé fait échouer les tests.

### Le chauffage, côté code

L'hiver est dans `calendar.rs` (du 1er novembre au 31 mars). Le besoin d'un foyer et le risque du froid sont des constantes de `people.rs` : `WOOD_PER_HOUSEHOLD` (15 kg par jour d'hiver) et `COLD_DEATH_FACTOR` (5). `nation.rs` forme les foyers (`household_head`) et leur vend le bois (`heat_homes`). Dans `economy.rs`, `needed_in_winter` fait stocker la scierie avant l'hiver et lui fait garder en banque le coût d'un hiver de ventes.

Les ordres de grandeur viennent de sources anciennes : Paris brûlait vers 1800 environ un tiers de corde de bois par habitant et par an, un stère de bois dur sec pèse 450 à 500 kg, et un bûcheron coupait de l'ordre d'un stère par jour. Le facteur 5 du froid est une hypothèse, à régler.

### Prix et salaires, côté code

`adjust_market` (`economy.rs`) fixe le prix du lendemain. Une entreprise en difficulté (`in_trouble`) le monte de 5 % (`PRICE_UP`) si elle a vendu ce jour-là. Sinon, il monte en cas de pénurie, toujours un jour de ventes, et baisse si le stock déborde ou si des clients refusent. Il ne descend jamais sous 1,2 fois le coût unitaire variable (`MIN_MARGIN`). Ensuite, `compete` (`nation.rs`) baisse de 1 % le prix d'un vendeur sans client quand un concurrent a vendu.

Deux règles évitent de payer pour rien. `workers_needed` n'embauche que pour les lots dont les matières sont en stock, mais garde toujours au moins un salarié. `legal_minimum_wage` donne à une entreprise sans salarié le plancher légal de ceux qu'elle pourrait embaucher : son coût unitaire compte ainsi le salaire qu'elle paiera vraiment. Les acheteurs passent par `sellers_by_price`, qui range les vendeurs par prix et mélange ceux à moins de 5 % du moins cher (`SAME_PRICE`).

### Le crédit, côté code

`finance.rs` tient la banque centrale, la banque et les dettes. `lend` prête à une entreprise au plus sa réserve (`cash_reserve`), moins ce qu'elle doit déjà ; `pay_wages` et `buy_from` l'appellent quand l'argent manque. Chaque soir, `pay_interest` fait payer un jour d'intérêts, `repay_debts` rembourse sur l'argent disponible et `check_bankruptcies` compte les jours de difficulté. L'État emprunte par `state_borrows`, que le moteur appelle à travers `World::borrow`, et paie ses intérêts dans `state_interest`.

`money_created` et `money_destroyed` comptent l'argent créé et détruit par la banque centrale. Le bilan de fin de partie et deux tests vérifient que l'argent total vaut celui du départ, plus le créé, moins le détruit.

Le plafond d'un prêt suit la réserve, donc le salaire que l'entreprise fixe elle-même. Quand les salariés manquent, salaires et dettes peuvent s'envoler ensemble : sans aucune loi, un moulin finit par proposer plus de 1 000 par jour et devoir plus de 30 000.

### Les logs, côté code

`src/logs.rs` lit le fichier de log (`LogPlan::read`) et écrit le CSV (`Log`). Il vérifie les colonnes avec les listes du langage des lois (`NATION_FIELDS`, `ITEMS`, `EntityKind::names`) et les lit à travers le trait `World`, comme une loi. `Every` vit dans `calendar.rs`, pour les lois comme pour les logs. Chaque jour, `run_day` remplit un `Report` ; `main.rs` l'ajoute au bilan de l'année et au log, qui compte ainsi naissances, morts et paiements des lois depuis sa ligne précédente.
