//! The genome: each citizen gets it at conception and keeps it for life.
//!
//! Seven character traits, each made of five genes. A gene has two alleles, one from the
//! mother and one from the father, and each allele pulls its trait up or down.
//! Spending, Work, Foresight and Daring shape behaviour (see people.rs and enterprise.rs),
//! Family and Mood only happiness, and Solidarity nothing yet.
//! The laws never see it, only the logs do (design note: `adn-personnalite-bonheur.md`).

use rand::{Rng, SeedableRng, rngs::StdRng, seq::SliceRandom};

/// Genes per trait. With five, a child gets 10 alleles per trait: children spread
/// around their parents' average, and a mutation moves a trait by one step only.
pub const GENES_PER_TRAIT: usize = 5;

/// Chance that an allele flips when it is passed on. With 70 alleles, about 7 % of
/// children carry a mutation.
pub const MUTATION_CHANCE: f64 = 0.001;

/// A trait at +0.4 or more (7 alleles up out of 10) earns the label of its upper end,
/// such as « travailleur »; at -0.4 or less, the label of its lower end, such as
/// « fainéant ». About 17 % of the first citizens are at each end.
pub const LABEL_THRESHOLD: f64 = 0.4;

/// Mixed into the seed of a run, so that the genes do not draw the same numbers as the
/// world. Any constant would do.
const GENE_SEED_MIX: u64 = 0x9E37_79B9_7F4A_7C15;

/// A character trait, from -1 to +1. The French names are those of the design note.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trait {
    /// Dépense: from stingy (« radin ») to big spender (« consumériste »)
    Spending,
    /// Travail: from lazy (« fainéant ») to hard-working (« travailleur »)
    Work,
    /// Famille: from loner (« solitaire ») to family-minded (« familial »)
    Family,
    /// Solidarité: from individualist (« individualiste ») to altruist (« altruiste »)
    Solidarity,
    /// Humeur: from pessimist (« pessimiste ») to optimist (« optimiste »)
    Mood,
    /// Audace: from cautious (« prudent ») to daring (« entrepreneur »)
    Daring,
    /// Prévoyance: from improvident (« imprévoyant ») to provident (« prévoyant »): the
    /// savings kept before treating oneself, for hard times and for the children
    Foresight,
}

const TRAITS: usize = Trait::ALL.len();

impl Trait {
    pub const ALL: [Trait; 7] = [
        Trait::Spending,
        Trait::Work,
        Trait::Family,
        Trait::Solidarity,
        Trait::Mood,
        Trait::Daring,
        Trait::Foresight,
    ];

    /// The name used in log files: `genes.work`.
    pub fn name(self) -> &'static str {
        match self {
            Trait::Spending => "spending",
            Trait::Work => "work",
            Trait::Family => "family",
            Trait::Solidarity => "solidarity",
            Trait::Mood => "mood",
            Trait::Daring => "daring",
            Trait::Foresight => "foresight",
        }
    }

    pub fn from_name(name: &str) -> Option<Trait> {
        Trait::ALL.into_iter().find(|t| t.name() == name)
    }
}

/// A gene: two alleles, the mother's then the father's. `true` pulls the trait up.
type Gene = [bool; 2];

/// The alleles of a citizen: five genes for each trait.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Genome {
    genes: [[Gene; GENES_PER_TRAIT]; TRAITS],
}

impl Default for Genome {
    /// An average genome: one allele up and one down in every gene, every trait at 0.
    fn default() -> Genome {
        Genome {
            genes: [[[true, false]; GENES_PER_TRAIT]; TRAITS],
        }
    }
}

impl Genome {
    /// A citizen of day 0: each allele is a coin toss.
    pub fn random(rng: &mut GeneRng) -> Genome {
        let mut genome = Genome::default();
        for allele in genome.genes.iter_mut().flatten().flatten() {
            *allele = rng.coin();
        }
        genome
    }

    /// A child: for each gene, one of the mother's two alleles and one of the father's,
    /// drawn at random as in meiosis. Then each allele may mutate.
    pub fn child(mother: &Genome, father: &Genome, rng: &mut GeneRng) -> Genome {
        let mut child = Genome::inherit(mother, father, rng);
        child.mutate(MUTATION_CHANCE, rng);
        child
    }

    /// One allele of each parent for every gene, without mutation.
    fn inherit(mother: &Genome, father: &Genome, rng: &mut GeneRng) -> Genome {
        let mut child = Genome::default();
        let parents = mother
            .genes
            .iter()
            .flatten()
            .zip(father.genes.iter().flatten());
        for (gene, (from_mother, from_father)) in child.genes.iter_mut().flatten().zip(parents) {
            *gene = [rng.pick(from_mother), rng.pick(from_father)];
        }
        child
    }

    /// Each allele flips with this chance. Returns the number of alleles flipped.
    fn mutate(&mut self, chance: f64, rng: &mut GeneRng) -> u32 {
        let mut flipped = 0;
        for allele in self.genes.iter_mut().flatten().flatten() {
            if rng.chance(chance) {
                *allele = !*allele;
                flipped += 1;
            }
        }
        flipped
    }

    /// The trait, from -1 (every allele down) to +1 (every allele up), by steps of 0.2.
    pub fn trait_value(&self, t: Trait) -> f64 {
        let alleles = self.genes[t as usize].as_flattened();
        let up = alleles.iter().filter(|&&allele| allele).count() as f64;
        let down = alleles.len() as f64 - up;
        (up - down) / alleles.len() as f64
    }

    /// At the upper end of the trait: +0.4 or more.
    pub fn is_high(&self, t: Trait) -> bool {
        self.trait_value(t) >= LABEL_THRESHOLD
    }

    /// At the lower end of the trait: -0.4 or less.
    pub fn is_low(&self, t: Trait) -> bool {
        self.trait_value(t) <= -LABEL_THRESHOLD
    }
}

#[cfg(test)]
impl Genome {
    /// Every allele up (every trait at +1), or every allele down (-1).
    pub fn uniform(up: bool) -> Genome {
        Genome {
            genes: [[[up; 2]; GENES_PER_TRAIT]; TRAITS],
        }
    }

    /// The same genome, with every allele of one trait up (+1) or down (-1).
    pub fn with_trait(mut self, t: Trait, up: bool) -> Genome {
        self.genes[t as usize] = [[up; 2]; GENES_PER_TRAIT];
        self
    }
}

/// The genes' own random generator. The genes never draw from the world's generator:
/// drawing them leaves every other random event of the history as it was.
pub struct GeneRng(StdRng);

impl GeneRng {
    /// The genes' generator for a run with this seed.
    pub fn new(seed: u64) -> GeneRng {
        GeneRng(StdRng::seed_from_u64(seed ^ GENE_SEED_MIX))
    }

    fn coin(&mut self) -> bool {
        self.0.random_bool(0.5)
    }

    fn chance(&mut self, chance: f64) -> bool {
        self.0.random_bool(chance)
    }

    /// One of the two alleles of a gene, at random.
    fn pick(&mut self, gene: &Gene) -> bool {
        if self.coin() { gene[0] } else { gene[1] }
    }

    /// Puts things in a random order. A newborn's tastes are drawn here, with the genes,
    /// though they are not inherited (see `Citizen::tastes`).
    pub fn shuffle<T>(&mut self, things: &mut [T]) {
        things.shuffle(&mut self.0);
    }
}

impl Default for GeneRng {
    fn default() -> GeneRng {
        GeneRng::new(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An average genome, except for the genes of one trait.
    fn with_genes(t: Trait, genes: [Gene; GENES_PER_TRAIT]) -> Genome {
        let mut genome = Genome::default();
        genome.genes[t as usize] = genes;
        genome
    }

    #[test]
    fn a_trait_counts_the_alleles_up_minus_the_alleles_down() {
        // The example of the design note: T/f, T/T, f/f, T/f and T/T give 6 T and 4 f
        let (t, f) = (true, false);
        let genome = with_genes(Trait::Work, [[t, f], [t, t], [f, f], [t, f], [t, t]]);

        assert!((genome.trait_value(Trait::Work) - 0.2).abs() < 1e-12);
        assert_eq!(genome.trait_value(Trait::Spending), 0.0);
        assert_eq!(Genome::uniform(true).trait_value(Trait::Daring), 1.0);
        assert_eq!(Genome::uniform(false).trait_value(Trait::Daring), -1.0);
    }

    #[test]
    fn a_label_takes_seven_alleles_out_of_ten() {
        let (t, f) = (true, false);
        let seven_up = with_genes(Trait::Daring, [[t, t], [t, t], [t, f], [t, f], [t, f]]);
        let six_up = with_genes(Trait::Daring, [[t, t], [t, t], [t, f], [t, f], [f, f]]);
        let seven_down = with_genes(Trait::Daring, [[f, f], [f, f], [f, t], [f, t], [f, t]]);

        assert!(seven_up.is_high(Trait::Daring));
        assert!(!six_up.is_high(Trait::Daring));
        assert!(seven_down.is_low(Trait::Daring));
        assert!(!seven_up.is_low(Trait::Daring));
    }

    #[test]
    fn about_one_first_citizen_in_six_is_at_each_end_of_a_trait() {
        // 7 alleles or more out of 10 on the same side: 176 chances in 1024, 17.2 %
        let mut rng = GeneRng::new(1);
        let genomes: Vec<Genome> = (0..20_000).map(|_| Genome::random(&mut rng)).collect();

        for t in Trait::ALL {
            let high = genomes.iter().filter(|g| g.is_high(t)).count() as f64 / 20_000.0;
            let low = genomes.iter().filter(|g| g.is_low(t)).count() as f64 / 20_000.0;
            assert!((high - 0.172).abs() < 0.01, "{t:?}: {high}");
            assert!((low - 0.172).abs() < 0.01, "{t:?}: {low}");
        }
    }

    #[test]
    fn a_child_gets_one_allele_of_each_gene_from_each_parent() {
        let mut rng = GeneRng::new(1);

        let child = Genome::inherit(&Genome::uniform(true), &Genome::uniform(false), &mut rng);

        // Every gene: up from the mother, down from the father, so every trait at 0
        assert_eq!(child, Genome::default());
    }

    #[test]
    fn each_allele_of_a_child_is_one_of_its_parents_alleles() {
        let mut rng = GeneRng::new(1);
        for _ in 0..100 {
            let mother = Genome::random(&mut rng);
            let father = Genome::random(&mut rng);

            let child = Genome::inherit(&mother, &father, &mut rng);

            let parents = mother
                .genes
                .iter()
                .flatten()
                .zip(father.genes.iter().flatten());
            for (gene, (from_mother, from_father)) in child.genes.iter().flatten().zip(parents) {
                assert!(from_mother.contains(&gene[0]));
                assert!(from_father.contains(&gene[1]));
            }
        }
    }

    #[test]
    fn a_parent_passes_on_either_allele_half_the_time() {
        let mut rng = GeneRng::new(1);
        let mother = Genome::default(); // one allele up and one down in every gene

        let mut up_from_mother = 0;
        for _ in 0..1000 {
            let child = Genome::inherit(&mother, &Genome::uniform(false), &mut rng);
            up_from_mother += child.genes.iter().flatten().filter(|gene| gene[0]).count();
        }

        // 1000 children with 35 genes each
        let share = up_from_mother as f64 / 35_000.0;
        assert!((share - 0.5).abs() < 0.02, "{share}");
    }

    #[test]
    fn about_one_allele_in_a_thousand_mutates() {
        let mut rng = GeneRng::new(1);
        let mut flipped = 0;
        for _ in 0..10_000 {
            flipped += Genome::default().mutate(MUTATION_CHANCE, &mut rng);
        }

        // 700 000 alleles: about 700 mutations
        assert!((600..=800).contains(&flipped), "{flipped}");
    }

    #[test]
    fn a_mutation_flips_an_allele() {
        let mut genome = Genome::uniform(true);

        assert_eq!(genome.mutate(1.0, &mut GeneRng::new(1)), 70);
        assert_eq!(genome, Genome::uniform(false));
    }

    #[test]
    fn the_same_seed_gives_the_same_genomes() {
        let first = Genome::random(&mut GeneRng::new(42));
        let again = Genome::random(&mut GeneRng::new(42));
        let other = Genome::random(&mut GeneRng::new(43));

        assert_eq!(first, again);
        assert_ne!(first, other);
    }

    #[test]
    fn log_names_lead_back_to_their_trait() {
        for t in Trait::ALL {
            assert_eq!(Trait::from_name(t.name()), Some(t));
        }
        assert_eq!(Trait::from_name("courage"), None);
    }
}
