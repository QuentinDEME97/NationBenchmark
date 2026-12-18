//! Reading a law file: YAML text → checked laws.
//! Every mistake is reported with the name of the law and the number of the rule,
//! before the simulation starts.

use serde::Deserialize;

use crate::calendar::Every;

use super::expr::{Expr, Scope};
use super::legislation::{Law, Rule, Verb};
use super::schema::{Action, EntityKind, ITEMS, NATION_FIELDS, Relation, has_payments, has_sales};

/// A law as written in the file, before it is checked.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LawText {
    law: String,
    description: Option<String>,
    from_year: Option<i64>,
    until_year: Option<i64>,
    rules: Vec<RuleText>,
}

/// One name or a list of names: `makes: bread` or `makes: [bread, flour]`.
#[derive(Deserialize)]
#[serde(untagged)]
enum OneOrMore {
    One(String),
    More(Vec<String>),
}

/// A rule as written in the file, before it is checked.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RuleText {
    entity: String,
    makes: Option<OneOrMore>,
    pays: Option<String>,
    pays_at_least: Option<String>,
    cannot: Option<String>,
    adds_to_price: Option<String>,
    merges_into: Option<String>,
    to: Option<String>,
    who: Option<String>,
    #[serde(rename = "if")]
    condition: Option<String>,
    every: Option<String>,
}

/// Reads and checks every law of a file.
pub fn read_laws(text: &str) -> Result<Vec<Law>, String> {
    check_no_leading_bang(text)?;
    let laws: Vec<LawText> = serde_saphyr::from_str(text).map_err(|error| error.to_string())?;
    laws.into_iter().map(check_law).collect()
}

/// YAML reads a value that starts with `!` as a "tag", not as text, then complains
/// about something else. `if: !target.adult` is an easy mistake: catch it first.
fn check_no_leading_bang(text: &str) -> Result<(), String> {
    for (index, line) in text.lines().enumerate() {
        let line = line.trim_start().trim_start_matches("- ");
        for key in ["if:", "pays:", "pays_at_least:", "adds_to_price:"] {
            let value = line.strip_prefix(key).unwrap_or("");
            if value.trim_start().starts_with('!') {
                return Err(format!(
                    "line {}: YAML reads a value starting with `!` as a tag. Write `not` instead of `!`, \
                     or put the formula in quotes",
                    index + 1
                ));
            }
        }
    }
    Ok(())
}

fn check_law(text: LawText) -> Result<Law, String> {
    let name = text.law;
    let from_year = text.from_year.unwrap_or(1);
    if from_year < 1 {
        return Err(format!("law \"{name}\": from_year must be 1 or more"));
    }
    if let Some(until_year) = text.until_year {
        if until_year <= from_year {
            return Err(format!(
                "law \"{name}\": until_year must come after from_year"
            ));
        }
    }
    if text.rules.is_empty() {
        return Err(format!("law \"{name}\": it has no rules"));
    }

    let mut rules = Vec::new();
    for (index, rule) in text.rules.into_iter().enumerate() {
        let rule = check_rule(rule)
            .map_err(|error| format!("law \"{name}\", rule {}: {error}", index + 1))?;
        rules.push(rule);
    }
    Ok(Law {
        name,
        description: text.description,
        from_year,
        until_year: text.until_year,
        rules,
    })
}

fn check_rule(text: RuleText) -> Result<Rule, String> {
    let entity = EntityKind::from_name(&text.entity).ok_or_else(|| {
        let known: Vec<&str> = EntityKind::ALL.iter().map(|kind| kind.name()).collect();
        format!(
            "unknown entity `{}` (known: {})",
            text.entity,
            known.join(", ")
        )
    })?;

    // Exactly one verb
    let written = [
        ("pays", &text.pays),
        ("pays_at_least", &text.pays_at_least),
        ("cannot", &text.cannot),
        ("adds_to_price", &text.adds_to_price),
        ("merges_into", &text.merges_into),
    ];
    let verbs: Vec<&str> = written
        .iter()
        .filter(|(_, value)| value.is_some())
        .map(|(name, _)| *name)
        .collect();
    if verbs.is_empty() {
        return Err(
            "no verb: write pays, pays_at_least, cannot, adds_to_price or merges_into".to_string(),
        );
    }
    if verbs.len() > 1 {
        return Err(format!(
            "one verb per rule, but this one has {}",
            verbs.join(" and ")
        ));
    }
    let verb_name = verbs[0];

    // Who the rule is about: `to:` for a payment, `who:` for an action, and for a merger
    // the company it merges into, which the verb names itself
    let targets_text = if verb_name == "merges_into" {
        if text.to.is_some() || text.who.is_some() {
            return Err("`merges_into` names what it merges into: no `to:` or `who:`".to_string());
        }
        text.merges_into.as_ref().unwrap()
    } else {
        let (targets_key, targets_text, wrong_key) = if verb_name == "cannot" {
            ("who", &text.who, &text.to)
        } else {
            ("to", &text.to, &text.who)
        };
        if wrong_key.is_some() {
            let other_key = if targets_key == "to" { "who" } else { "to" };
            return Err(format!(
                "`{verb_name}` uses `{targets_key}:`, not `{other_key}:`"
            ));
        }
        targets_text.as_ref().ok_or_else(|| {
            format!("`{verb_name}` needs `{targets_key}:` (who the rule is about)")
        })?
    };
    let targets = Relation::from_name(targets_text).ok_or_else(|| {
        let known: Vec<&str> = Relation::ALL
            .iter()
            .map(|relation| relation.name())
            .collect();
        format!(
            "unknown relation `{targets_text}` (known: {})",
            known.join(", ")
        )
    })?;
    if let Some(start) = targets.starts_from() {
        if start != entity {
            return Err(format!(
                "a {} has no `{}`: only a {} has",
                entity.name(),
                targets.name(),
                start.name()
            ));
        }
    }

    // The verb itself
    let verb = match verb_name {
        "pays" => Verb::Pays(check_formula(
            "pays",
            text.pays.as_ref().unwrap(),
            entity,
            targets,
        )?),
        "pays_at_least" => {
            if !has_payments(entity, targets) {
                return Err("`pays_at_least` only covers wages: write `entity: Company` and `to: employees`".to_string());
            }
            Verb::PaysAtLeast(check_formula(
                "pays_at_least",
                text.pays_at_least.as_ref().unwrap(),
                entity,
                targets,
            )?)
        }
        "adds_to_price" => {
            if !has_sales(entity, targets) {
                return Err(
                    "`adds_to_price` only covers sales: write `entity: Company` and `to: State`"
                        .to_string(),
                );
            }
            Verb::AddsToPrice(check_formula(
                "adds_to_price",
                text.adds_to_price.as_ref().unwrap(),
                entity,
                targets,
            )?)
        }
        "merges_into" => {
            if targets != Relation::Public {
                return Err(
                    "`merges_into` only knows `public`: the public company of the same trade"
                        .to_string(),
                );
            }
            Verb::MergesInto
        }
        _ => {
            let action_name = text.cannot.as_ref().unwrap();
            let action = Action::from_name(action_name).ok_or_else(|| {
                let known: Vec<&str> = Action::ALL.iter().map(|action| action.name()).collect();
                format!(
                    "unknown action `{action_name}` (known: {})",
                    known.join(", ")
                )
            })?;
            if entity != action.actor() || targets != action.targets() {
                return Err(format!(
                    "`cannot: {}` goes with `entity: {}` and `who: {}`",
                    action.name(),
                    action.actor().name(),
                    action.targets().name()
                ));
            }
            Verb::Cannot(action)
        }
    };

    let condition = match &text.condition {
        Some(condition) => Some(check_formula("if", condition, entity, targets)?),
        None => None,
    };

    let every = match &text.every {
        None => Every::Day,
        Some(every) => {
            if verb_name != "pays" {
                return Err("`every` only goes with `pays`".to_string());
            }
            Every::from_name(every).ok_or_else(|| {
                let known: Vec<&str> = Every::ALL.iter().map(|every| every.name()).collect();
                format!("unknown period `{every}` (known: {})", known.join(", "))
            })?
        }
    };

    let makes = check_makes(text.makes, entity)?;

    Ok(Rule {
        entity,
        makes,
        verb,
        targets,
        condition,
        every,
    })
}

/// `makes:` picks companies by what they make: every name must be a known item.
fn check_makes(makes: Option<OneOrMore>, entity: EntityKind) -> Result<Vec<String>, String> {
    let names = match makes {
        None => return Ok(vec![]),
        Some(OneOrMore::One(name)) => vec![name],
        Some(OneOrMore::More(names)) => names,
    };
    if entity != EntityKind::Company {
        return Err("`makes` only goes with `entity: Company`".to_string());
    }
    if names.is_empty() {
        return Err("`makes` needs at least one item".to_string());
    }
    for name in &names {
        if !ITEMS.contains(&name.as_str()) {
            return Err(format!(
                "unknown item `{name}` in makes (known: {})",
                ITEMS.join(", ")
            ));
        }
    }
    Ok(names)
}

/// Reads a formula and checks every name in it: `self.` names a field of the entity,
/// `target.` a field of what the relation leads to.
fn check_formula(
    key: &str,
    text: &str,
    entity: EntityKind,
    targets: Relation,
) -> Result<Expr, String> {
    let in_formula = |error: String| format!("in `{key}: {text}`: {error}");
    let formula = Expr::parse(text).map_err(in_formula)?;

    for variable in formula.variables() {
        let name = variable.name.as_str();
        let problem = match variable.scope {
            Scope::Me => missing_field(entity, name),
            Scope::Target => missing_field(targets.target_kind(), name),
            Scope::Price if !ITEMS.contains(&name) => Some(format!(
                "unknown item `{name}` in price.{name} (known: {})",
                ITEMS.join(", ")
            )),
            Scope::Nation if !NATION_FIELDS.contains(&name) => Some(format!(
                "unknown name `{name}` in nation.{name} (known: {})",
                NATION_FIELDS.join(", ")
            )),
            _ => None,
        };
        if let Some(problem) = problem {
            return Err(in_formula(problem));
        }
    }
    Ok(formula)
}

/// What is wrong with a field name on this kind of entity, if anything.
fn missing_field(kind: EntityKind, name: &str) -> Option<String> {
    let names = kind.names();
    if names.contains(&name) {
        None
    } else {
        Some(format!(
            "a {} has no `{name}` (it has: {})",
            kind.name(),
            names.join(", ")
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The error for a law file, with the indentation of the test removed.
    fn error(text: &str) -> String {
        let margin = text
            .lines()
            .filter(|line| !line.trim().is_empty())
            .map(|line| line.len() - line.trim_start().len())
            .min()
            .unwrap_or(0);
        let lines: Vec<&str> = text
            .lines()
            .map(|line| line.get(margin..).unwrap_or(""))
            .collect();
        match read_laws(&lines.join("\n")) {
            Ok(_) => panic!("these laws should be refused"),
            Err(error) => error,
        }
    }

    #[test]
    fn the_shipped_law_files_are_valid() {
        let default = read_laws(include_str!("../../laws/default.yaml")).unwrap();
        assert!(!default.is_empty());
        let none = read_laws(include_str!("../../laws/none.yaml")).unwrap();
        assert!(none.is_empty());
        let without_dividend = read_laws(include_str!("../../laws/sans_dividende.yaml")).unwrap();
        assert_eq!(without_dividend.len(), default.len() - 1);
    }

    #[test]
    fn a_complete_rule_is_read() {
        let laws = read_laws(
            "- law: allocations
  from_year: 10
  rules:
    - entity: State
      pays: price.bread * target.children
      to: citizens
      if: target.children > 0
      every: month",
        )
        .unwrap();
        let rule = &laws[0].rules[0];

        assert_eq!(laws[0].from_year, 10);
        assert_eq!(rule.entity, EntityKind::State);
        assert_eq!(rule.targets, Relation::Citizens);
        assert_eq!(rule.every, Every::Month);
        assert!(matches!(rule.verb, Verb::Pays(_)));
        assert!(rule.condition.is_some());
    }

    #[test]
    fn makes_picks_companies_by_what_they_make() {
        let laws = read_laws(
            "- law: TVA réduite
  rules:
    - entity: Company
      makes: bread
      adds_to_price: self.price * 0.055
      to: State
- law: contrat
  rules:
    - entity: Company
      makes: [wheat, flour, bread]
      cannot: fire
      who: employees",
        )
        .unwrap();

        assert_eq!(laws[0].rules[0].makes, vec!["bread"]);
        assert_eq!(laws[1].rules[0].makes, vec!["wheat", "flour", "bread"]);
    }

    #[test]
    fn laws_see_five_statistics_of_the_year_and_not_the_others() {
        let laws = read_laws(
            "- law: relance
  rules:
    - entity: State
      pays: nation.gdp_per_capita * 0.01
      to: citizens
      if: nation.unemployment_rate > 0.1 and nation.inflation < 0.05 and nation.budget_balance > -0.03 and nation.public_debt_ratio < 0.6",
        );
        assert!(laws.is_ok());

        let error = error(
            "
            - law: L
              rules:
                - entity: State
                  pays: nation.gini_income
                  to: citizens",
        );
        assert!(error.contains("unknown name `gini_income`"), "{error}");
    }

    #[test]
    fn a_merger_rule_is_read() {
        let laws = read_laws(
            "- law: fusion
  rules:
    - entity: Company
      makes: [bread, flour]
      merges_into: public
      if: target.money > 0",
        )
        .unwrap();
        let rule = &laws[0].rules[0];

        assert!(matches!(rule.verb, Verb::MergesInto));
        assert_eq!(rule.targets, Relation::Public);
        assert_eq!(rule.makes, vec!["bread", "flour"]);
        assert!(rule.condition.is_some());
    }

    #[test]
    fn a_vat_rule_is_read() {
        let laws = read_laws(
            "- law: TVA
  rules:
    - entity: Company
      adds_to_price: self.price * 0.2
      to: State",
        )
        .unwrap();
        let rule = &laws[0].rules[0];

        assert!(matches!(rule.verb, Verb::AddsToPrice(_)));
        assert_eq!(
            (rule.entity, rule.targets),
            (EntityKind::Company, Relation::State)
        );
        assert!(laws[0].moves_money());
    }

    #[test]
    fn mistakes_are_explained() {
        let cases = [
            (
                "
                - law: L
                  rules:
                    - entity: Compagny
                      pays: 1
                      to: State",
                "law \"L\", rule 1: unknown entity `Compagny` (known: Citizen, Company, State)",
            ),
            (
                "
                - law: L
                  rules:
                    - entity: Company
                      to: employees",
                "law \"L\", rule 1: no verb: write pays, pays_at_least, cannot, adds_to_price or merges_into",
            ),
            (
                "
                - law: L
                  rules:
                    - entity: Company
                      pays: 1
                      cannot: fire
                      to: employees",
                "law \"L\", rule 1: one verb per rule, but this one has pays and cannot",
            ),
            (
                "
                - law: L
                  rules:
                    - entity: Company
                      pays: 1",
                "law \"L\", rule 1: `pays` needs `to:` (who the rule is about)",
            ),
            (
                "
                - law: L
                  rules:
                    - entity: Company
                      pays: 1
                      to: employes",
                "law \"L\", rule 1: unknown relation `employes` (known: employees, owner, public, \
                 employer, children, parents, partner, citizens, adults, companies, State)",
            ),
            (
                "
                - law: L
                  rules:
                    - entity: Citizen
                      pays: 1
                      to: employees",
                "law \"L\", rule 1: a Citizen has no `employees`: only a Company has",
            ),
            (
                "
                - law: L
                  rules:
                    - entity: Company
                      merges_into: owner",
                "law \"L\", rule 1: `merges_into` only knows `public`: the public company of the same trade",
            ),
            (
                "
                - law: L
                  rules:
                    - entity: Company
                      merges_into: public
                      to: State",
                "law \"L\", rule 1: `merges_into` names what it merges into: no `to:` or `who:`",
            ),
            (
                "
                - law: L
                  rules:
                    - entity: Citizen
                      merges_into: public",
                "law \"L\", rule 1: a Citizen has no `public`: only a Company has",
            ),
            (
                "
                - law: L
                  rules:
                    - entity: State
                      pays_at_least: 1
                      to: citizens",
                "law \"L\", rule 1: `pays_at_least` only covers wages: write `entity: Company` and `to: employees`",
            ),
            (
                "
                - law: L
                  rules:
                    - entity: Company
                      makes: [bread, cake]
                      pays: 1
                      to: State",
                "law \"L\", rule 1: unknown item `cake` in makes (known: bread, flour, wheat, water, salt, logs, \
                 firewood, beer, bran, pork, charcuterie)",
            ),
            (
                "
                - law: L
                  rules:
                    - entity: Citizen
                      makes: bread
                      pays: 1
                      to: State",
                "law \"L\", rule 1: `makes` only goes with `entity: Company`",
            ),
            (
                "
                - law: L
                  rules:
                    - entity: Citizen
                      adds_to_price: 1
                      to: State",
                "law \"L\", rule 1: `adds_to_price` only covers sales: write `entity: Company` and `to: State`",
            ),
            (
                "
                - law: L
                  rules:
                    - entity: Company
                      adds_to_price: self.price * 0.2
                      to: State
                      every: month",
                "law \"L\", rule 1: `every` only goes with `pays`",
            ),
            (
                "
                - law: L
                  rules:
                    - entity: Company
                      cannot: fire
                      to: employees",
                "law \"L\", rule 1: `cannot` uses `who:`, not `to:`",
            ),
            (
                "
                - law: L
                  rules:
                    - entity: Company
                      cannot: hire
                      who: employees",
                "law \"L\", rule 1: unknown action `hire` (known: fire)",
            ),
            (
                "
                - law: L
                  rules:
                    - entity: Company
                      pays: price.bread * * 4
                      to: employees",
                "law \"L\", rule 1: in `pays: price.bread * * 4`: unexpected `*` at character 15",
            ),
            (
                "
                - law: L
                  rules:
                    - entity: Company
                      pays: 1
                      to: employees
                      if: target.salary > 0",
                "law \"L\", rule 1: in `if: target.salary > 0`: a Citizen has no `salary` (it has: age, \
                 adult, savings, wage, employed, seeking, days_employed, hungry, cold, employer, children, parents, partner)",
            ),
            (
                "
                - law: L
                  rules:
                    - entity: Citizen
                      pays: price.butter
                      to: State",
                "law \"L\", rule 1: in `pays: price.butter`: unknown item `butter` in price.butter \
                 (known: bread, flour, wheat, water, salt, logs, firewood, beer, bran, pork, charcuterie)",
            ),
            (
                "
                - law: L
                  rules:
                    - entity: Citizen
                      pays: 1
                      to: State
                      every: monthly",
                "law \"L\", rule 1: unknown period `monthly` (known: day, week, month, year)",
            ),
            (
                "
                - law: L
                  from_year: 10
                  until_year: 5
                  rules:
                    - entity: Citizen
                      pays: 1
                      to: State",
                "law \"L\": until_year must come after from_year",
            ),
        ];

        for (text, expected) in cases {
            assert_eq!(error(text), expected);
        }
    }

    #[test]
    fn a_leading_bang_gets_a_clear_message() {
        let message = error(
            "
            - law: L
              rules:
                - entity: State
                  pays: 1
                  to: citizens
                  if: !target.adult",
        );
        assert!(
            message.starts_with("line 7: YAML reads a value starting with `!` as a tag"),
            "{message}"
        );

        // In quotes, `!` means `not`
        let laws = read_laws(
            "- law: L\n  rules:\n    - {entity: State, pays: '1', to: citizens, if: '!target.adult'}",
        );
        assert!(laws.is_ok());
    }

    #[test]
    fn yaml_mistakes_show_the_line() {
        let message = error(
            "
            - law: L
              rules:
                - entity: Company
                  pay: 1
                  to: employees",
        );
        assert!(message.contains("unknown field `pay`"), "{message}");
        assert!(message.contains("line 5"), "{message}"); // the text starts with an empty line
    }
}
