# Rust Supply

Simulation économique et démographique d'une nation, en Rust, jour après jour. Des citoyens naissent, travaillent, mangent, se chauffent, boivent à l'auberge et meurent. Des entreprises produisent eau, sel, blé, farine, pain, bière, grumes et bois de chauffage. Une banque centrale et une banque prêtent. Des lois écrites en YAML taxent, redistribuent et encadrent.

## Travailler avec l'utilisateur

- Il écrit en français : répondre en français.
- Code simple, facile à lire et à comprendre. Commentaires du code en anglais.
- Les fichiers qu'il lit (lois, configurations de log, documentation) sont en français.
- Quand il dit « on ne code rien », proposer et discuter sans toucher au code.
- Poser la question avant une décision de conception qui change le comportement du monde.
- Le but premier est le réalisme. Ne pas ajouter de garde-fou dans les comportements pour rendre le monde viable (un seuil de ventes pour ouvrir une entreprise, par exemple) : ce sont les lois qui l'équilibrent. Un monde sans lois adaptées peut s'effondrer : c'est normal, il faut le mesurer et le dire.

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
  - `finance.rs` : banque centrale, banque, prêts à terme (`Loan`), défauts et faillites ;
  - `people.rs` : citoyens ;
  - `genome.rs` : le génome, six traits hérités à la conception (Dépense et Travail agissent dans `people.rs`) ;
  - `enterprise.rs` : les entreprises fondées par les citoyens (fonder, part du propriétaire, fermeture, héritage) ;
  - `start.rs` : le jour 0 et ses onze entreprises ;
  - `law_view.rs` : `impl World for Nation`.
- `laws/` : `default.yaml` (la constitution par défaut, huit lois), `none.yaml`, `sans_dividende.yaml`.
- `logs/` : `economie.yaml`, `genome.yaml`, `bonheur.yaml`. Git ignore les CSV produits.

Une journée (`run_day`) suit cet ordre :

1. marché du travail ;
2. production, achats entre entreprises, pain, chauffage, puis la soirée à l'auberge ;
3. salaires, intérêts, prix du lendemain et concurrence, échéances et remboursements, défauts (faillites et fermetures), part des propriétaires ;
4. lois, puis intérêts de l'État en fin d'année ;
5. naissances, couples, décès, puis les entrepreneurs fondent leurs entreprises.

## Règles du monde

- **Trois couches.** La physique du monde et les comportements sont en Rust (`src/world/`). Ce qui relève d'une décision politique va dans les lois YAML. « Personne ne travaille pour moins d'un pain » est un comportement ; le salaire minimum est une loi.
- **L'argent ne se crée ni ne se perd.** Seule la banque centrale crée de l'argent (quand elle prête) et en détruit (quand on la rembourse). L'argent total vaut celui du départ, plus le créé, moins le détruit, et des tests le vérifient. Tout nouveau flux déplace de l'argent d'un compte à un autre.
- **Le moteur ne voit le monde qu'à travers le trait `World`.** Pour un nouveau nom utilisable dans les lois, l'ajouter dans `schema.rs`, puis sa valeur dans `law_view.rs`. Il devient aussi une colonne de log.
- **Les lois ne voient pas les gènes.** Seuls les logs les voient (`genes.<trait>`, lu sur la `Nation` et non par `World`). Une loi ne s'appuie que sur l'observable : emploi, épargne, âge.
- **Déterminisme.** Même fichier de lois et même graine donnent la même histoire. Tout le hasard passe par deux générateurs semés par la graine : le `StdRng` du monde, et le `GeneRng` des gènes. Tirer des gènes ne change donc aucun autre tirage. Ne jamais prendre une décision qui dépend de l'ordre d'itération d'un `HashMap`.
- **Chaque entreprise garde au moins un salarié.** C'est pourquoi la nation part de 60 habitants : à 20, les salaires obligatoires coûtaient autant que tout le pain vendu. Dans une entreprise privée, c'est le propriétaire, qui travaille sans salaire.
- **Une entreprise fermée reste dans la liste**, pour que les autres gardent leur place (`EntityRef::Company`, `Citizen.employer`). Elle ne produit ni ne vend, et les lois ne la voient plus ; toute boucle sur les entreprises doit la sauter.
- **Dépendances** : `rand` 0.9, `serde`, `serde-saphyr`. N'en ajouter une que si c'est nécessaire.

## Vérifier un changement

- `cargo fmt`, `cargo clippy --all-targets` sans avertissement, `cargo test` (185 tests, 1 ignoré).
- Les tests chargent les fichiers livrés (`laws/*.yaml`, `logs/*.yaml`) : les garder valides.
- Un refactor ne doit pas changer l'histoire. Comparer la sortie de `cargo run --release -- laws/default.yaml 42` avant et après : elle doit être identique.
- Juger une expérience sur plusieurs graines (1 à 10, médianes) : une seule graine peut tromper. La population médiane trompe même sur dix graines : le même monde donne 159 ou 129 habitants selon les tirages. Le prix du pain se fixe sur un palier (0,55, 0,95 ou 1,35 : le prix maximal des radins à Dépense −0,6, −0,4 ou −0,2), et la population suit ce palier. Comparer plutôt des parts, comme le taux d'emploi des adultes.
- Nommer les tests comme des phrases : `a_company_in_trouble_for_a_year_goes_bankrupt`.

## Documentation

- La Claude Doc « Rust Supply — le langage des lois » décrit le langage des lois, la constitution, la monnaie, le budget, les expériences et les logs, avec une partie pour les développeurs : https://claude.ai/code/artifact/e96ec1eb-386b-46f9-9a07-52f506ee8c37. La mettre à jour quand un nom, une règle, une loi ou un résultat change.
- Le projet claude.ai « Rust Supply » contient les conceptions à venir :
  - `claude/adn-personnalite-bonheur.md` : ADN, personnalité, bonheur, services non vitaux ;
  - `claude/benchmark-electoral.md` : benchmark électoral d'agents IA.
- La Claude Doc « Rust Supply — emploi, métiers et entrepreneurs » garde les décisions et les pistes sur l'emploi, les nouveaux métiers, le gène Audace et les entreprises privées : https://claude.ai/artifact/Ub9AJoH3p1hxdQ39bwWDvD.

## Points connus

- La banque ne peut pas payer son banquier : l'écart entre ses deux taux ne rapporte pas un salaire.
- Le bûcheron ne peut pas payer son salarié obligatoire près d'un jour sur deux : le prix plancher ne compte que le coût variable. Une brasserie séparée de l'auberge mourait de la même façon (étape 4) : elle vendait 13 à 35 L par jour, perdait de l'argent, passait en difficulté et montait son prix de 5 % par jour. L'auberge répercutait la hausse, ses clients partaient, et les deux restaient bloquées à des prix absurdes, sans ventes ni moyen d'en sortir. L'auberge brasse donc elle-même.
- Pas d'inflation : le prix maximal du pain de chaque citoyen est fixe, en argent.
- Le plafond d'emprunt suit les ventes : la banque prête tant que les échéances restent sous 35 % des ventes (`MAX_INSTALMENTS_SHARE`). Une entreprise sans ventes n'emprunte donc rien : une boulangerie qui a perdu ses clients et son argent reste un zombie, sans stock ni moyen de redémarrer.
- La faim tue en 3 jours (`FOOD_RESERVE_DAYS`). Quand la seule boulangerie ou le seul moulin qui vend s'arrête (sa propriétaire meurt sans héritier, par exemple), les autres sont des zombies sans argent ni crédit, et la nation meurt en 3 à 5 jours : 61 morts de faim en cinq jours (graine 1), 67 en un seul jour (graine 5).
- Une entreprise privée sans dette ne fait jamais défaut : si elle ne vend plus rien, elle reste ouverte, et son propriétaire y travaille sans revenu jusqu'à sa mort.
- Le tableau annuel n'affiche pas l'année où la nation s'éteint. Le log CSV, lui, écrit une dernière ligne.
- La dérive seule déplace la moyenne d'un trait d'environ 0,07 en un siècle (écart-type sur les graines 1 à 10). Un effet de sélection devra dépasser ce bruit : après l'étape 2, aucun n'est encore mesurable sur 20 runs.
- Les plus radins (Dépense à −0,6 ou moins, environ 5 %) ont un prix maximal sous le prix du pain : ils n'en achètent qu'affamés, ont faim deux jours sur trois et sont les moins heureux (−0,28 contre +0,88). Le chômage rend aussi les travailleurs moins heureux que les fainéants (0,49 contre 1,05).
- Rien d'autre n'ancre le niveau des prix. Quand une entreprise baissait son prix au premier jour d'invendus, une dizaine de petites boulangeries faisaient glisser prix et salaires vers zéro avant l'an 50, car le salaire minimum indexé (deux pains) suivait. Depuis que la baisse attend une semaine d'invendus, le pain se tient vers 1 à 1,4.
- Sans salaire minimum, les salaires tombent vers un pain par jour, le plancher de comportement, alors que le pain reste vers 1,4 : on a faim, on fait peu d'enfants, et 8 nations sur 10 s'éteignent. Le salaire minimum indexé n'entraîne plus les prix vers zéro, et avec lui 3 nations sur 10 s'éteignent ; un salaire minimum fixe de 1,1 vaut moins d'un pain et ne suffit pas (7 sur 10).
- Avant le prix de revient, une entreprise en difficulté montait son prix de 5 % par jour où elle vendait, et empruntait pour payer des intrants de plus en plus chers : sur le blé et la farine, cela finissait en famine avec des prix qui flambent, parfois en hyperinflation (salaires à 664 796, graine 6).
- Une ferme sème chaque année toute sa terre (`land`, en hectares), quel que soit son stock. Au jour 0, la ferme publique a de quoi nourrir la population de départ et un quart de plus (`LAND_MARGIN`) : 43 ha pour 60 habitants. Une ferme privée reçoit la terre de sa part des clients, et un quart de plus. Une ferme garde la semence de toute sa terre ; une ferme nouvelle l'achète au moment de semer.
- Avant, la ferme planifiait ses semailles sur la demande. Une cible de stock lui faisait prendre la semence au blé à manger avant juillet : 4 nations sur 10 mouraient de faim avant l'an 10 (v9). Un plan de paysan (stock, consommation jusqu'à la récolte, semence, marge) supprimait ces morts (v10), mais une ferme privée qui prenait des clients faisait semer peu ou rien à la ferme publique ; et le rationnement par le prix (+1 % par jour tant que le stock ne tient pas jusqu'à la récolte) faisait flamber les prix, car les entreprises achètent leurs intrants à tout prix.
- Le surplus s'entasse. En 45 ans, la ferme publique accumule 120 000 à 157 000 kg, huit à onze ans de consommation (graine 4). Chaque bien garde le coût de sa production (coût moyen pondéré, voir la suite prévue) : le blé stocké ne fait pas monter le prix du blé vendu. Des contrats, avec l'État notamment, devront un jour absorber ce surplus.
- Le salaire d'un poste ne monte que si un candidat l'a refusé parce qu'il payait trop peu (`WAGE_UP`). Avant, un poste vacant montait le salaire de 2 % par jour même quand personne ne cherchait de travail ; le plafond (ce que rapporte un ouvrier au prix de l'entreprise) suivait, car le prix suit le coût. Quand la population baissait, les 13 postes de la ferme ne se pourvoyaient plus : son salaire passait de 1,9 à 39,6 en deux ans (graine 4), et la nation mourait dans l'hyperinflation. Plus la ferme avait de terre, plus tôt (extinction médiane à l'an 49 avec 35 ou 43 ha, à l'an 25 avec 69 ha).
- La population ne croît plus : elle reste entre 50 et 120 habitants (60 naissances pour 120 décès en 39 ans, graine 3). Ce n'est pas faute de couples : deux femmes de 18 à 49 ans sur trois vivent en couple, et une célibataire ne trouve aucun homme libre de son âge que 7 % du temps. C'est la faim, deux fois. Hors effondrements, il naît 41 enfants pour 1 000 habitants par an et il en meurt 42, dont 8 de faim : sans ces morts de faim, la population croîtrait de 0,7 % par an. Et une femme en couple a trop faim pour concevoir (`FAMINE_BELOW`) 31 % des jours où elle le pourrait : un tiers des grossesses attendues n'ont pas lieu, plus de la moitié quand le pain dépasse 1,5 (graines 1 à 10, mesuré le 17 décembre 2026).
- Hors effondrements, la faim tue surtout faute d'argent. Sur 363 morts de faim (graines 1 à 10), 303 n'avaient pas de quoi payer le pain en vente ce jour-là : 132 salariés, 86 propriétaires, 85 adultes sans emploi ; 50 ont trouvé les boulangeries vides. Le payeur du ménage (souvent le conjoint ou un parent) avait 0,85 en médiane, le pain le moins cher en vente coûtait 1,05. L'aide alimentaire ne paie que si l'épargne est sous `price.bread`, un prix moyen : elle manque ceux qui ont un peu moins que le pain en vente. Un propriétaire ne touche pas de salaire : une nation compte 5 à 12 entreprises privées (médianes par graine), mais 86 de ces morts sont des propriétaires. Pendant les effondrements, ce sont les boulangeries vides (385 morts sur 387).
- Une entreprise publique concurrencée par des privées perd ses clients mais garde un salarié payé. Quand « un an en difficulté » menait à la faillite, elle faisait faillite presque chaque année (92 à 271 faillites par siècle). Avec les prêts à terme, il faut des échéances impayées pendant presque dix ans : 0 à 6 faillites par siècle.
- Une petite entreprise qui garde son salarié obligatoire pour de faibles ventes le fait payer à ses clients : le sel passe de 0,4 à 10 le kilo en un an (0,42 kg vendu par jour), le litre d'eau de 0,01 à 0,15.
- Le prix du pain s'installe là où les citoyens les plus radins le refusent. Toucher au bas de la courbe de demande déplace donc tout le niveau des prix, et la population, car le dividende et le revenu universel ne suivent pas le prix du pain : avec 1,75 + 1,25 × Dépense, le pain doublait et la population médiane perdait un quart.

## Suite prévue

- Fait : le génome (étape 1 de la note ADN), avec un sixième trait, l'Audace (prudent → entrepreneur).
- Fait : Dépense et Travail (étape 2). Le prix maximal du pain vaut 1,75 + 2 × Dépense, au moins 0,25. Le salaire sous lequel un citoyen refuse un poste vaut le prix du pain × (1,5 + 0,5 × Dépense − 0,5 × Travail), jamais moins d'un pain. Un fainéant ne cherche du travail que dans le besoin (la faim, ou moins de 10 pains d'épargne), et dans le besoin chacun accepte un poste payé un pain.
- Fait : le bonheur, comme indicateur (étape 3). Chaque soir, une note du jour : −2 si faim, sinon +1 si nourri ; −1 si froid ; pour un adulte, ±Travail selon qu'il a un emploi, ±Famille selon qu'il vit en couple, +0,5 × Famille avec un enfant en vie ; pour un radin, jusqu'à −Dépense avec 30 pains d'épargne ; moins le deuil (2 pour un conjoint ou un enfant, 1 pour un parent, × 0,99 par jour). Le bonheur fait chaque jour un trentième du chemin vers Humeur + la note. Les lois voient `nation.happiness` (la moyenne des adultes), les logs le bonheur par profil (`happiness.<trait>.low`, `.high`). Il ne change aucun comportement.
- Fait : les lois voient qui cherche du travail, `target.seeking` (un adulte sans emploi qui cherche) et `nation.seekers` (leur nombre). À l'an 100, environ 87 % des adultes sans emploi cherchent ; les autres sont des fainéants qui ont encore de l'épargne.
- Fait : les services non vitaux (étape 4). L'auberge, publique comme les autres, brasse elle-même la bière qu'elle vend au litre : 5 kg de blé et 25 L d'eau font 20 L, en 7 jours, pour 2,1 journées de travail (brasser 200 L ou servir 10 L prend une journée). Elle règle sa production sur la demande, comme les autres. Chaque soir, un adulte a un budget d'envies : 2,5 % × (Dépense + 0,4) de son épargne au-delà de 30 pains, rien pour un radin. S'il paie au moins un demi (25 cl), il va à l'auberge et boit ce que son budget paie, jusqu'à un litre (`MAX_BEER_PER_EVENING`, dans `people.rs`). Le bonheur d'un dépensier (Dépense au-dessus de 0) gagne son trait Dépense un soir à l'auberge, et le perd un soir à la maison. Graines 1 à 10, constitution par défaut : 0,9 L par soirée en moyenne (les trois quarts des buveurs vont jusqu'au litre), 45 soirées par jour à l'an 100 ; sur les dix dernières années, 5 aubergistes, et 36 % des adultes ont un emploi au lieu de 28 % ; 3 faillites par siècle au lieu de 13,5 ; le puits vend assez d'eau pour payer son salarié, et son litre retombe d'environ 0,19 à 0,01. Sans plafond, on buvait 2 L par soirée (jusqu'à 12 L pour les plus riches), et 45 % des adultes avaient un emploi. Les lois voient `price.beer` et le nombre de salariés d'une entreprise (`self.workers`) ; les logs comptent les soirées (`evenings`).
- Décidé : les entreprises du jour 0 restent publiques. Une entreprise fondée par un citoyen lui appartient : il touche ses bénéfices, et elle ferme pour de bon si elle échoue.
- Fait : les entreprises fondées par les citoyens (étape 5, `enterprise.rs`). Un entrepreneur (Audace +0,4 ou plus) cherche une affaire une fois par an en moyenne. Il suit un signal tiré au hasard : la moitié du temps le plus gros gain, sinon la plus forte marge (chance : Audace / 2) ou les clients repartis sans rien (chance : (1 − Audace) / 2). Aucun seuil : il fonde dès que son signal désigne un métier, la banque mise à part, et échoue si les clients ne viennent pas. Il copie la recette d'une entreprise du métier et vend 5 % moins cher. Le capital vaut 100 pains : son épargne au-delà du coussin de 30 pains, et la banque prête le reste. Une ferme emprunte un an de ses coûts, semence comprise, et ne rembourse rien avant sa première récolte ; ce prêt de fondation se rembourse sur cinq ans, et la banque l'accorde sans regarder les ventes. Il y travaille sans salaire, et prend chaque soir 10 % de l'argent au-delà de la réserve. Un intrant que la recette refait et que personne ne vend (le levain) est démarré chez lui. Quand elle fait défaut sur un prêt, l'entreprise ferme pour de bon : son argent rembourse la banque, le reste va au propriétaire, la dette restante est effacée. À sa mort, elle passe au conjoint, sinon à l'aîné ; sans héritier, elle ferme. Les lois voient `self.private`, la relation `owner` (les `employees` ne comptent pas le propriétaire), `nation.companies` et `nation.private_companies` ; les logs comptent `founded` et `closed`. Le dividende national de la constitution par défaut ne touche que les entreprises publiques (`if: not self.private`). Résultats du 16 décembre 2026 (graines 1 à 10, constitution par défaut sans salaire minimum, baisse de prix après une semaine d'invendus, aucun seuil, couple sans épargne) : 8 nations sur 10 s'éteignent. En annulant un seul changement : salaire minimum indexé remis, 3 sur 10 ; baisse de prix immédiate, 3 sur 10 (mais les prix tombent à zéro) ; seuil de gain remis, 7 sur 10 ; épargne du couple remise, 8 sur 10 ; salaire minimum fixe de 1,1, 7 sur 10. La constitution actuelle (salaire minimum indexé) en perd donc 3 sur 10, de famines où blé et farine flambent.
- Décidé le 16 décembre 2026 : plus d'épargne pour former un couple ; une entreprise ne baisse son prix pour des invendus qu'après une semaine d'invendus de suite (`UNSOLD_DAYS`), puis attend une autre semaine ; le salaire minimum indexé, retiré un temps, est resté dans la constitution par défaut : avec la baisse différée, il ne fait plus glisser les prix, et sans lui 8 nations sur 10 meurent de faim.
- Fait le 16 décembre 2026 : le prix de revient et le crédit à terme.
  - Une entreprise qui vend sous son prix de revient le monte de 1 % par jour où elle vend, jusqu'à lui, jamais au-delà (`cost_price`, `PRICE_UP_TO_COSTS`). Une pénurie qu'elle ne peut combler la fait toujours monter de 5 %. Cela remplace « en difficulté, +5 % par jour ». (Le prix de revient divisait d'abord ce qu'elle paie par ce qu'elle vend ; c'est maintenant le coût de production de son stock, voir plus bas.)
  - Chaque prêt a son échéancier (`Loan`, dans `finance.rs`) : un an pour les besoins courants, cinq ans pour fonder (à partir de la première récolte pour une ferme). Une échéance impayée repousse la fin d'un jour, une demi-échéance d'une demi-journée, jusqu'à dix ans après le début. Au-delà, c'est le défaut : faillite si l'entreprise est publique, fermeture si elle est privée. Cela remplace « un an en difficulté ». L'argent au-delà de la réserve rembourse toujours les prêts avant les dividendes.
  - La banque prête tant que les échéances restent sous 35 % des ventes, lissées sur 30 jours (un an pour une affaire saisonnière). Le prêt de fondation en est dispensé ; une entreprise nouvelle part sans ventes.
  - Résultats (graines 1 à 10, constitution par défaut) : 8 nations sur 10 s'éteignent (9 en v8) ; 0 à 6 faillites par siècle au lieu de 1 à 301. Variantes mesurées, aucune ne sauve le monde : l'ancien plafond (réserve moins dette), 10 sur 10 ; sans prix de revient, 10 sur 10 ; les deux, 9 sur 10 ; l'ancienne planification de la ferme, 8 sur 10 mais des morts bien plus tardives (an 15 à 95) ; une ferme qui monte son prix de 1 % quand son stock ne tiendra pas jusqu'à la récolte, 8 sur 10 ; une entreprise publique qui peut toujours emprunter jusqu'à sa réserve, 7 sur 10 ; ces deux-là ensemble, 10 sur 10. Deux fragilités dominaient : la pénurie avant la récolte et la faim en 3 jours (voir les points connus).
- Fait le 16 décembre 2026 : une ferme sème toute sa terre (voir les points connus). Graines 1 à 10, constitution par défaut : les dix nations s'éteignent, aucune avant l'an 17, extinction médiane à l'an 49 (v9 : 8 sur 10, dont 4 avant l'an 10, médiane à l'an 33,5 ; plan de paysan : an 46 avec rationnement, an 56 sans). La graine 42 meurt à l'an 82, dans une hyperinflation. Le coup final reste la faim qui tue en 3 jours.
- Fait le 16 décembre 2026 : le salaire d'un poste ne monte que si un candidat l'a refusé pour son salaire, et chaque bien garde le coût de sa production. Ce qu'une entreprise paie (salaires, intérêts, échéances, intrants au prix d'achat, et pour la ferme la semence prise à son stock) s'accumule dans son travail en cours (`work_cost`), passe dans son stock à la production (`stock_cost`), et chaque unité vendue emporte le coût moyen du stock : c'est le prix de revient. Le stock du jour 0 vaut son prix de vente. Graines 1 à 10 : 7 nations sur 10 s'éteignent (au lieu de 10), à l'an 74,5 en médiane (au lieu de 49), et plus aucune hyperinflation. Les morts restantes : la faim qui tue en 3 jours après l'arrêt d'un fournisseur (121 habitants morts en quatre jours, graine 6), et le manque de naissances.
- En réflexion (rien de codé) :
  - le taux de la banque centrale fixé par une loi (décidé), qui suivrait l'inflation : quel indice, quelle syntaxe, quelle règle par défaut ;
  - des stocks stratégiques de l'État : quelle unité (des kilos, ou des jours de consommation), quels biens se gardent, et une part limitée de la production pour ne pas affamer le marché ;
  - des lois de soutien aux entreprises en difficulté : prise en charge de la dette, prêts à taux zéro ;
  - des contrats d'approvisionnement : un acheteur et un vendeur s'engagent sur un prix, une quantité, une durée et une livraison progressive, à côté du marché libre ; un contrat transfère le risque et peut entraîner des défaillances en chaîne. L'État pourrait contractualiser (acheter le surplus de la ferme, par exemple). Reste à décider si les entreprises en concluent d'elles-mêmes, ou seulement les propriétaires et l'État ;
  - la faim (prochaine étape, décidée) : un déficit cumulé, demi-rations comprises, plutôt que des jours sans manger ; seuils de dégradation et de mort à fixer ; vulnérabilité par l'âge, un gène de résistance plus tard ;
  - ouvertes par les mesures du 16 décembre 2026 : un propriétaire qui ferme une entreprise qui ne vend plus rien ; le crédit d'une entreprise sans ventes (une entreprise publique, garantie par l'État ?).
- Prévu : les autres métiers, Famille et Solidarité, puis le processus électoral.
- Écarté à l'étape 5 : un seuil de taille pour fonder (la part des ventes devait occuper un travailleur à plein temps) et l'exclusion des fermes. Ils gardaient le monde viable, mais ce sont des garde-fous de comportement : c'est aux lois d'équilibrer.
- Écarté à l'étape 4 : deux règles de prix pour une entreprise en difficulté. Elle ne monterait son prix que si aucun client ne l'a refusé ce jour-là, et un jour sans vente, avec du stock en trop, elle le baisserait de 1 %. Elles sauvaient la brasserie séparée, mais l'auberge qui brasse n'en a pas besoin.
- Pistes discutées, pas encore décidées : spectacles, meubles, porcher et charcutier, textile, sage-femme, temps de travail, emplois publics, chocs (mauvaises récoltes, hivers rudes), forêt qui s'épuise, journal, logement.
