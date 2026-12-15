# ADN, personnalité et bonheur

> Statut : conception, rien n'est codé. C'est la base du futur processus électoral (voir `claude/benchmark-electoral.md`).

## Objectif

Donner à chaque citoyen une personnalité héritée de ses parents, et un bonheur qui résume comment il vit. La personnalité change ses comportements économiques : dépenser, travailler, fonder une famille. Le bonheur sert d'abord d'indicateur, puis de base au vote.

## Principes

1. **L'ADN ne change pas pendant la vie.** Il change seulement d'une génération à l'autre, par l'héritage, les mutations à la naissance et la sélection (qui a des enfants, qui meurt).
2. **Les événements passent par le bonheur, pas par l'ADN.** Un chômeur bien nourri n'en devient pas moins travailleur. S'il est travailleur, il est malheureux, et ce malheur pèse sur ses choix.
3. **Les lois ne voient pas les gènes.** Elles ne voient que ce qu'un État peut observer : l'emploi, l'épargne, l'âge, et un bonheur moyen, comme un sondage. Les logs, eux, voient tout.

Pourquoi un ADN fixe : les fréquences des allèles ne bougent qu'avec les naissances et les décès. Un changement mesuré dans les logs vient donc de la sélection, sans se mélanger avec les effets des événements vécus.

## Le génome

### Cinq traits, cinq copies

Chaque trait est un axe de −1 à +1. Le génome répète les cinq gènes cinq fois : 25 gènes, chacun avec deux allèles (un de la mère, un du père), soit 50 allèles par citoyen.

Pourquoi répéter : avec un seul gène par trait, deux parents n'ont que 4 combinaisons possibles pour ce trait. Leurs enfants se ressemblent alors peu, et une mutation fait un grand saut. Avec 5 copies, l'enfant hérite de 10 allèles par trait, soit 1 024 combinaisons. Les enfants se répartissent autour de la moyenne des parents, et une mutation ne déplace le trait que d'un cran.

### Allèles et valeur d'un trait

Un allèle vaut + ou −. Pour le Travail : T (travailleur) ou f (fainéant). La valeur du trait est (nombre de + moins nombre de −) / 10 : un nombre de −1 à +1, par pas de 0,2.

Exemple : un citoyen qui porte T/f, T/T, f/f, T/f et T/T a 6 T et 4 f. Son trait vaut (6 − 4) / 10 = +0,2.

### Transmission

- À la naissance, pour chaque gène, chaque parent transmet l'un de ses deux allèles, tiré au hasard, comme dans la méiose.
- Les gènes se tirent indépendamment les uns des autres. Pas de crossing-over au début.
- Mutation : chaque allèle s'inverse avec une probabilité de 1 sur 1 000 à la naissance. Avec 50 allèles, environ 5 % des naissances portent une mutation.
- Les 60 habitants de départ reçoivent chaque allèle à pile ou face. Chaque trait suit alors une courbe en cloche : la plupart des gens sont un peu des deux, et environ 17 % ont au moins 7 + sur 10 (trait de +0,4 ou plus).
- Option : un peu de hasard à la naissance, pour l'éducation. Chez les humains, la personnalité est héritable à environ 40 %.

### Dominance (option)

Par défaut, le trait est la moyenne des allèles (effet additif). Pour un ou deux gènes, on peut garder une vraie dominance, gène par gène. Si l'allèle « fainéant » est récessif, deux parents travailleurs qui le portent ont une chance sur quatre d'avoir un enfant fainéant.

### Étiquettes

Une étiquette vient d'un seuil sur le trait. Par exemple, « travailleur » à +0,4 ou plus et « fainéant » à −0,4 ou moins : environ 17 % de chaque, au départ. Le seuil fixe la part de chaque profil. Comme consumériste et radin sont les deux bouts du même axe, un citoyen ne peut pas être les deux.

## Les cinq gènes

| Gène | De −1 à +1 | Ce qu'il change |
|---|---|---|
| Dépense | radin → consumériste | prix maximal du pain, part de l'épargne dépensée en services, salaire attendu |
| Travail | fainéant → travailleur | salaire demandé ; le fainéant ne cherche du travail que si son épargne s'épuise |
| Famille | solitaire → familial | chance de former un couple et d'avoir des enfants |
| Solidarité | individualiste → altruiste | aide aux proches, puis le vote |
| Humeur | pessimiste → optimiste | niveau de bonheur de base |

Candidat pour la phase électorale : un gène **Méfiance** (crédule → méfiant), qui fixe combien de temps un citoyen se souvient des promesses non tenues.

## Branchements sur le code existant

| Comportement | Aujourd'hui | Avec l'ADN |
|---|---|---|
| Prix maximal du pain (`max_bread_price`, `people.rs`) | tiré au hasard entre 0,5 et 3 (`random_max_price`) | 1,75 + 1,25 × Dépense : même plage, mais hérité |
| Salaire sous lequel on refuse de travailler (`labor_market`, `nation.rs`) | un pain, pour tout le monde | prix du pain × (base + a × Dépense − b × Travail), jamais moins d'un pain ; base, a et b à régler |
| Chercher un emploi | tout adulte sans emploi prend le meilleur salaire proposé | le fainéant ne cherche que si son épargne passe sous quelques jours de pain |
| Former un couple (`can_form_couple`, `COUPLE_CHANCE_PER_DAY`) | même chance pour tous, et 60 pains d'épargne à deux (`MARRY_SAVINGS_BREADS`) | chance multipliée selon le gène Famille |
| Concevoir | selon l'âge, et pas en cas de famine | chance multipliée selon le gène Famille |
| Payer pour ses proches (`payer_index`, `heat_homes`) | le plus riche de la famille paie le pain ; le plus riche du foyer paie le bois | un altruiste pourrait aider au-delà, plus tard |

## Le bonheur

### Note du jour

Chaque jour, le citoyen reçoit une note qui additionne :

- avoir mangé (+), ou avoir faim (−) ;
- avoir eu chaud, ou froid un jour d'hiver (−) ;
- un travail, ou un chômage, qui convient au gène Travail : un travailleur employé (+) ou au chômage (−), un fainéant au chômage (+) ou employé (−) ;
- des envies de dépense satisfaites ou non : un consumériste qui a pu acheter des services (+), sinon (−) ;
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

De nouvelles entreprises vendent du non-vital. Par exemple, une auberge fait de la bière avec du blé, de l'eau et du travail. Chaque jour, un citoyen y dépense une part de son épargne au-delà d'un coussin de sécurité. Le gène Dépense fixe cette part : rien pour un radin. L'argent qui dort aujourd'hui dans l'épargne circulerait, et l'auberge achèterait du blé à la ferme.

## La sélection

- Un couple a besoin de 60 pains d'épargne pour se former. Les radins et les travailleurs devraient donc avoir plus d'enfants, et leurs allèles se répandre.
- Les lois changent cette pression : des allocations généreuses rendent la fainéantise moins coûteuse.
- Avec trois ou quatre générations par siècle, l'effet sera lent. On le suit dans les logs : moyenne de chaque trait, part de chaque profil, fréquence des allèles.

## Ce que verront les lois et les logs

- **Lois** : aucun gène. Seulement l'observable (emploi, épargne, âge) et, pour la nation, un bonheur moyen comme un sondage (`nation.happiness`, à créer).
- **Logs** : tout. Les traits, les profils, les allèles et le bonheur, citoyen par citoyen ou en moyenne.

## Ordre de construction proposé

1. Le génome seul, sans effet : héritage, mutation et colonnes de log. Vérifier que les fréquences des allèles restent stables tant qu'aucun gène ne change les comportements.
2. Dépense et Travail, branchés sur le prix maximal du pain et le salaire demandé.
3. Le bonheur, comme indicateur.
4. Les services non vitaux.
5. Famille et Solidarité.
6. Le processus électoral.

## Questions ouvertes

- Dominance réelle pour certains gènes, ou effet additif partout ?
- Faut-il du hasard à la naissance pour l'éducation, et combien ?
- Quels seuils pour les étiquettes, donc quelle part de chaque profil au départ ?
- Plus tard, une « habitude » à côté de l'ADN, sans le toucher : elle part du gène, dérive avec les événements et y revient lentement, comme le bonheur autour de son niveau de base.
- Ajouter le gène Méfiance pour les élections ?
