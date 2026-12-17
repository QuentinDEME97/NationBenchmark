# ADN, personnalité et bonheur

> Statut : les étapes 1 à 5 sont codées (le génome dans `supply/src/world/genome.rs`, Dépense, Travail et le bonheur dans `people.rs`, 15 décembre 2026 ; l'auberge, puis les entreprises fondées par les citoyens dans `enterprise.rs`, 16 décembre 2026). Le reste est en conception. C'est la base du futur processus électoral (voir `claude/benchmark-electoral.md`). Les pistes sur l'emploi, les métiers et le gène Audace sont dans la Claude Doc « Rust Supply — emploi, métiers et entrepreneurs ».

## Objectif

Donner à chaque citoyen une personnalité héritée de ses parents, et un bonheur qui résume comment il vit. La personnalité change ses comportements économiques : dépenser, travailler, fonder une famille. Le bonheur sert d'abord d'indicateur, puis de base au vote.

## Principes

1. **L'ADN ne change pas pendant la vie.** Il change seulement d'une génération à l'autre, par l'héritage, les mutations à la naissance et la sélection (qui a des enfants, qui meurt).
2. **Les événements passent par le bonheur, pas par l'ADN.** Un chômeur bien nourri n'en devient pas moins travailleur. S'il est travailleur, il est malheureux, et ce malheur pèse sur ses choix.
3. **Les lois ne voient pas les gènes.** Elles ne voient que ce qu'un État peut observer : l'emploi, l'épargne, l'âge, et un bonheur moyen, comme un sondage. Les logs, eux, voient tout.

Pourquoi un ADN fixe : les fréquences des allèles ne bougent qu'avec les naissances et les décès. Un changement mesuré dans les logs vient donc de la sélection, sans se mélanger avec les effets des événements vécus.

## Le génome

### Six traits, cinq copies

Chaque trait est un axe de −1 à +1. Le génome répète les six gènes cinq fois : 30 gènes, chacun avec deux allèles (un de la mère, un du père), soit 60 allèles par citoyen.

Pourquoi répéter : avec un seul gène par trait, deux parents n'ont que 4 combinaisons possibles pour ce trait. Leurs enfants se ressemblent alors peu, et une mutation fait un grand saut. Avec 5 copies, l'enfant hérite de 10 allèles par trait, soit 1 024 combinaisons. Les enfants se répartissent autour de la moyenne des parents, et une mutation ne déplace le trait que d'un cran.

### Allèles et valeur d'un trait

Un allèle vaut + ou −. Pour le Travail : T (travailleur) ou f (fainéant). La valeur du trait est (nombre de + moins nombre de −) / 10 : un nombre de −1 à +1, par pas de 0,2.

Exemple : un citoyen qui porte T/f, T/T, f/f, T/f et T/T a 6 T et 4 f. Son trait vaut (6 − 4) / 10 = +0,2.

### Transmission

- À la naissance, pour chaque gène, chaque parent transmet l'un de ses deux allèles, tiré au hasard, comme dans la méiose.
- Les gènes se tirent indépendamment les uns des autres. Pas de crossing-over au début.
- Mutation : chaque allèle s'inverse avec une probabilité de 1 sur 1 000. Avec 60 allèles, environ 6 % des naissances portent une mutation.
- Le génome de l'enfant est tiré à la conception, et la grossesse le garde : le père peut mourir avant la naissance.
- Les 60 habitants de départ reçoivent chaque allèle à pile ou face. Chaque trait suit alors une courbe en cloche : la plupart des gens sont un peu des deux, et environ 17 % ont au moins 7 + sur 10 (trait de +0,4 ou plus).
- Option : un peu de hasard à la naissance, pour l'éducation. Chez les humains, la personnalité est héritable à environ 40 %.

### Dominance (option)

Par défaut, le trait est la moyenne des allèles (effet additif). Pour un ou deux gènes, on peut garder une vraie dominance, gène par gène. Si l'allèle « fainéant » est récessif, deux parents travailleurs qui le portent ont une chance sur quatre d'avoir un enfant fainéant.

### Étiquettes

Une étiquette vient d'un seuil sur le trait. Par exemple, « travailleur » à +0,4 ou plus et « fainéant » à −0,4 ou moins : environ 17 % de chaque, au départ. Le seuil fixe la part de chaque profil. Comme consumériste et radin sont les deux bouts du même axe, un citoyen ne peut pas être les deux.

## Les six gènes

| Gène | De −1 à +1 | Ce qu'il change |
|---|---|---|
| Dépense | radin → consumériste | prix maximal du pain, part de l'épargne bue à l'auberge, salaire attendu |
| Travail | fainéant → travailleur | salaire demandé ; le fainéant ne cherche du travail que si son épargne s'épuise |
| Famille | solitaire → familial | chance de former un couple et d'avoir des enfants |
| Solidarité | individualiste → altruiste | aide aux proches, puis le vote |
| Humeur | pessimiste → optimiste | niveau de bonheur de base |
| Audace | prudent → entrepreneur | fonder une entreprise, emprunter, s'accrocher à une affaire qui perd de l'argent ; plus tard, le vote |

Candidat pour la phase électorale : un gène **Méfiance** (crédule → méfiant), qui fixe combien de temps un citoyen se souvient des promesses non tenues.

## Branchements sur le code existant

| Comportement | Aujourd'hui | Avec l'ADN |
|---|---|---|
| Prix maximal du pain (`max_bread_price`, `people.rs`) | tiré au hasard entre 0,5 et 3 | codé : 1,75 + 2 × Dépense, au moins 0,25 |
| Salaire sous lequel on refuse de travailler (`lowest_wage_accepted`) | un pain, pour tout le monde | codé : prix du pain × (1,5 + 0,5 × Dépense − 0,5 × Travail), jamais moins d'un pain |
| Chercher un emploi (`looks_for_work`) | tout adulte sans emploi prend le meilleur salaire proposé | codé : le fainéant ne cherche que dans le besoin |
| Être dans le besoin (`is_in_need`) | — | codé : la faim, ou moins de 10 pains d'épargne ; on accepte alors tout poste payé un pain |
| Boire à l'auberge (`outing_budget`, `go_out`) | — | codé : chaque soir, 2,5 % × (Dépense + 0,4) de l'épargne au-delà de 30 pains, rien pour un radin ; s'il paie un demi, l'adulte va à l'auberge et boit ce que ce budget paie, jusqu'à un litre |
| Former un couple (`can_form_couple`, `COUPLE_CHANCE_PER_DAY`) | même chance pour tous, sans épargne exigée depuis le 16 décembre 2026 | chance multipliée selon le gène Famille |
| Concevoir | selon l'âge, et pas en cas de famine | chance multipliée selon le gène Famille |
| Fonder une entreprise (`found_companies`, `enterprise.rs`) | — | codé : un entrepreneur (Audace +0,4 ou plus) cherche une affaire une fois par an ; l'Audace fixe le signal suivi (plus gros gain, plus forte marge, clients repartis) |
| Payer pour ses proches (`payer_index`, `heat_homes`) | le plus riche de la famille paie le pain ; le plus riche du foyer paie le bois | un altruiste pourrait aider au-delà, plus tard |

## Le bonheur

### Note du jour

Chaque jour, le citoyen reçoit une note qui additionne :

- avoir mangé (+), ou avoir faim (−) ;
- avoir eu chaud, ou froid un jour d'hiver (−) ;
- un travail, ou un chômage, qui convient au gène Travail : un travailleur employé (+) ou au chômage (−), un fainéant au chômage (+) ou employé (−) ;
- des envies de dépense satisfaites ou non : un dépensier qui a bu à l'auberge (+), sinon (−) ;
- une épargne rassurante pour un radin (+) ;
- un partenaire et des enfants (+, selon le gène Famille) ;
- un deuil récent (−, qui s'efface avec le temps).

### Lissage et niveau de base

Le bonheur suit la note du jour, lissée sur environ un mois, autour d'un niveau de base fixé par le gène Humeur :

```
bonheur du lendemain = bonheur × 29/30 + (niveau de base + note du jour) / 30
```

Quand rien ne change, il revient vers son niveau de base, comme l'adaptation qu'on observe chez les humains.

### Usages, par étapes

1. Un indicateur dans les logs : bonheur moyen, et bonheur moyen par profil.
2. Les sondages et le vote (voir `claude/benchmark-electoral.md`).
3. Plus tard, des choix : démissionner, avoir moins d'enfants, émigrer.

## Les services non vitaux

De nouvelles entreprises vendent du non-vital. La première est l'auberge, publique comme les autres entreprises du jour 0 (codée le 16 décembre 2026).

- **Elle brasse elle-même la bière qu'elle sert.** 5 kg de blé et 25 L d'eau font 20 L, en 7 jours de fermentation. Brasser 200 L, ou servir 10 L, prend une journée de travail : un brassin de 20 L demande 2,1 journées. Elle part à 20 L par jour, puis règle sa production sur la demande, et ne brasse rien quand son stock suffit.
- **Chaque soir, un adulte a un budget d'envies** : une part de son épargne au-delà d'un coussin de 30 pains. Cette part vaut 2,5 % × (Dépense + 0,4) par jour : rien pour un radin (−0,4 ou moins), 1 % à 0, 2 % à +0,4, 3,5 % à +1.
- **S'il paie au moins un demi (25 cl), il va à l'auberge et boit ce que son budget paie, jusqu'à un litre** (`MIN_BEER_PER_EVENING`, `MAX_BEER_PER_EVENING` dans `people.rs`). En dessous d'un demi, la bière est trop chère pour lui : ce refus fait baisser le prix, comme pour le pain. Les enfants n'y vont pas.
- **Pourquoi un litre au plus** : c'est quatre demis de bière à 5 %, soit quatre verres standard, le double du repère de santé publique pour une journée (2 verres par jour, 10 par semaine). Pour une soirée moyenne, on compte aujourd'hui 0,5 à 1 L par personne. Les rations médiévales d'un gallon d'ale par jour (4,5 L), données aux moines et à certains ouvriers, comptaient la boisson de toute la journée, souvent plus légère ; le paysan moyen buvait bien moins, faute de grain. Notre bière, avec 250 g de blé par litre, a une force ordinaire.
- **Le bonheur** d'un adulte dépensier (Dépense au-dessus de 0) gagne son trait Dépense un soir à l'auberge, et le perd un soir à la maison.

Une première version séparait la brasserie de l'auberge. La brasserie mourait en un à cinq ans sur les 10 graines. Elle payait son salarié obligatoire pour 13 à 35 L par jour, passait en difficulté, et montait son prix de 5 % par jour. L'auberge répercutait la hausse, ses clients partaient, et les deux restaient bloquées. C'est le défaut connu du bûcheron : le prix plancher ne compte que le coût variable.

Résultats, graines 1 à 10, constitution par défaut :

| Sur les dix dernières années | Sans auberge | Auberge sans plafond | Auberge, 1 L au plus |
|---|---|---|---|
| Adultes avec un emploi | 28 % | 45 % | 36 % (30 % à 43 % selon la graine) |
| Aubergistes | — | 10 | 5 |
| Salariés de la ferme | 15 | 22 | 16 |
| Litres par soirée, en moyenne | — | 2 | 0,9 |
| Faillites par siècle | 13,5 | 2,5 | 3 |
| Bonheur moyen des adultes | 0,76 | 0,93 | 0,84 |
| Bonheur des travailleurs | 0,49 | 0,88 | 0,72 |
| Bonheur des consuméristes | 0,90 | 1,09 | 0,97 |

- Chaque graine gagne des emplois. La population médiane bouge moins que le hasard d'une graine à l'autre.
- Avec le plafond, environ 45 adultes vont à l'auberge chaque soir à l'an 100, et les trois quarts boivent le litre entier. Sans plafond, la quantité montait avec la Dépense (1,2 L à −0,2, 2 L à 0, 2,5 à 2,8 L à +0,6), jusqu'à une douzaine de litres pour les plus riches.
- Le puits vend enfin assez d'eau pour payer son salarié : son prix retombe d'environ 0,19 à 0,01 le litre.

## La sélection

- Former un couple ne demande plus d'épargne (16 décembre 2026) : ce passage ne sélectionne plus les radins ni les travailleurs. Quelle pression de sélection garder est une question ouverte.
- Les lois changent cette pression : des allocations généreuses rendent la fainéantise moins coûteuse.
- Avec trois ou quatre générations par siècle, l'effet sera lent. On le suit dans les logs : moyenne de chaque trait, part de chaque profil, fréquence des allèles.
- Sans sélection, la dérive seule déplace déjà la moyenne d'un trait d'environ 0,07 en un siècle (écart-type sur les graines 1 à 10). Un effet de sélection devra dépasser ce bruit, et se juger sur plusieurs graines.

## Ce que verront les lois et les logs

- **Lois** : aucun gène. Seulement l'observable (emploi, recherche d'emploi, épargne, âge) et, pour la nation, un bonheur moyen comme un sondage (`nation.happiness`, la moyenne des adultes). L'auberge est une entreprise comme les autres : `price.beer`, et `self.workers` pour ses salariés.
- **Logs** : tout. Les traits, les profils, les allèles et le bonheur, citoyen par citoyen ou en moyenne. Aujourd'hui : `genes.<trait>` (la moyenne), `genes.<trait>.low` et `genes.<trait>.high` (la part des citoyens à −0,4 ou moins, à +0,4 ou plus), dans `supply/logs/genome.yaml` ; `happiness.<trait>.low` et `happiness.<trait>.high` (le bonheur moyen des adultes à chaque bout d'un trait), dans `supply/logs/bonheur.yaml`.

## Ordre de construction proposé

1. Le génome seul, sans effet : héritage, mutation et colonnes de log. Fait le 15 décembre 2026. Les gènes ont leur propre générateur aléatoire : l'histoire de chaque graine reste identique, et les moyennes ne bougent qu'au hasard.
2. Dépense et Travail, branchés sur le prix maximal du pain et le salaire demandé. Fait le 15 décembre 2026, avec deux corrections trouvées en testant :
   - sans règle du besoin, les citoyens refusaient un salaire d'un pain même affamés, et sans salaire minimum la nation mourait de faim en 3 jours ;
   - avec 1,75 + 1,25 × Dépense, le pain doublait (de 0,60 à 1,21) et la population médiane tombait de 156 à 115, car le prix s'installe là où les plus radins refusent le pain. Avec 1,75 + 2 × Dépense, au moins 0,25, on retrouve 0,60 et 159 habitants (constitution par défaut, graines 1 à 10).
3. Le bonheur, comme indicateur. Fait le 15 décembre 2026, sans le terme des envies de dépense, ajouté à l'étape 4 avec l'auberge. Poids retenus : faim −2, sinon nourri +1 ; froid −1 ; ±Travail selon l'emploi, ±Famille selon le couple, +0,5 × Famille avec un enfant en vie ; radin : jusqu'à −Dépense avec 30 pains d'épargne ; deuil 2 (conjoint, enfant) ou 1 (parent), × 0,99 par jour. Premiers résultats (graines 1 à 10, constitution par défaut, an 100) :
   - bonheur moyen des adultes : +0,76 ;
   - les fainéants (1,05) sont plus heureux que les travailleurs (0,49), car la plupart des adultes sont sans emploi ;
   - les plus radins (Dépense à −0,6 ou moins) refusent le pain au prix courant jusqu'à avoir faim : 68 % ont faim, et leur bonheur tombe à −0,28.
4. Les services non vitaux, avec l'auberge, publique comme les autres entreprises du jour 0. Fait le 16 décembre 2026 : l'auberge brasse elle-même sa bière, et la part des adultes qui ont un emploi passe de 28 % à 36 % (voir « Les services non vitaux »).
5. Les entreprises fondées par les citoyens, portées par l'Audace. Fait le 16 décembre 2026 (voir la doc « emploi, métiers et entrepreneurs ») : sur les graines 1 à 10, les entrepreneurs fondent surtout des boulangeries et des auberges. Avec la constitution par défaut, la concurrence fait tomber prix et salaires vers zéro, car le salaire minimum suit le pain ; un salaire minimum fixe en argent les ancre.
6. Famille et Solidarité.
7. Le processus électoral.

## Questions ouvertes

- Dominance réelle pour certains gènes, ou effet additif partout ?
- Faut-il du hasard à la naissance pour l'éducation, et combien ?
- Quels seuils pour les étiquettes, donc quelle part de chaque profil au départ ?
- Plus tard, une « habitude » à côté de l'ADN, sans le toucher : elle part du gène, dérive avec les événements et y revient lentement, comme le bonheur autour de son niveau de base.
- Ajouter le gène Méfiance pour les élections ?
- Quelle pression de sélection, maintenant que former un couple ne demande plus d'épargne ?
