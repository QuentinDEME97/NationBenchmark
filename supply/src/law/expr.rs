//! Formulas of the law language, such as `price.bread * 4` or
//! `target.children > 0 and self.savings < 100 * price.bread`.
//!
//! A formula is read once, when the laws are loaded, then computed many times.
//! There are only numbers: a condition is worth 1 when true and 0 when false.

use std::fmt;

/// Where a variable is read.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Scope {
    /// `self.<field>`: the entity the rule is about (`self` is a Rust keyword, hence `Me`)
    Me,
    /// `target.<field>`: the entity that receives the payment or the action
    Target,
    /// `price.<item>`
    Price,
    /// `nation.<name>`
    Nation,
}

/// A name in a formula, such as `self.wage`.
#[derive(Clone, Debug, PartialEq)]
pub struct Variable {
    pub scope: Scope,
    pub name: String,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Operator {
    Add,
    Subtract,
    Multiply,
    Divide,
    Less,
    LessOrEqual,
    Greater,
    GreaterOrEqual,
    Equal,
    NotEqual,
    And,
    Or,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Function {
    Min,
    Max,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    Number(f64),
    Variable(Variable),
    Negate(Box<Expr>),
    Not(Box<Expr>),
    Binary(Operator, Box<Expr>, Box<Expr>),
    Call(Function, Vec<Expr>),
}

impl Expr {
    /// Reads a formula. On error, says what is wrong and at which character.
    pub fn parse(text: &str) -> Result<Expr, String> {
        let tokens = tokenize(text)?;
        let mut parser = Parser { tokens, next: 0 };
        let expr = parser.or()?;
        match parser.peek() {
            None => Ok(expr),
            // A comma here is almost always a decimal comma, as in French
            Some((Token::Symbol(","), at)) => Err(format!(
                "unexpected `,` at character {at} (decimals take a dot: 0.2, not 0,2)"
            )),
            Some((token, at)) => Err(format!("unexpected `{token}` at character {at}")),
        }
    }

    /// Computes the formula. `value` gives the value of each variable.
    pub fn eval(&self, value: &dyn Fn(&Variable) -> f64) -> f64 {
        match self {
            Expr::Number(number) => *number,
            Expr::Variable(variable) => value(variable),
            Expr::Negate(expr) => -expr.eval(value),
            Expr::Not(expr) => truth(expr.eval(value) == 0.0),
            Expr::Binary(operator, left, right) => {
                operator.apply(left.eval(value), right.eval(value))
            }
            Expr::Call(function, arguments) => {
                let values = arguments.iter().map(|argument| argument.eval(value));
                match function {
                    Function::Min => values.fold(f64::INFINITY, f64::min),
                    Function::Max => values.fold(f64::NEG_INFINITY, f64::max),
                }
            }
        }
    }

    /// Every variable used in the formula.
    pub fn variables(&self) -> Vec<&Variable> {
        match self {
            Expr::Number(_) => vec![],
            Expr::Variable(variable) => vec![variable],
            Expr::Negate(expr) | Expr::Not(expr) => expr.variables(),
            Expr::Binary(_, left, right) => {
                let mut all = left.variables();
                all.extend(right.variables());
                all
            }
            Expr::Call(_, arguments) => arguments
                .iter()
                .flat_map(|argument| argument.variables())
                .collect(),
        }
    }
}

/// A condition as a number: 1 for true, 0 for false.
fn truth(condition: bool) -> f64 {
    if condition { 1.0 } else { 0.0 }
}

impl Operator {
    fn apply(&self, a: f64, b: f64) -> f64 {
        match self {
            Operator::Add => a + b,
            Operator::Subtract => a - b,
            Operator::Multiply => a * b,
            // Dividing by zero gives 0, so that a law never asks for an infinite amount
            Operator::Divide => {
                if b == 0.0 {
                    0.0
                } else {
                    a / b
                }
            }
            Operator::Less => truth(a < b),
            Operator::LessOrEqual => truth(a <= b),
            Operator::Greater => truth(a > b),
            Operator::GreaterOrEqual => truth(a >= b),
            Operator::Equal => truth(a == b),
            Operator::NotEqual => truth(a != b),
            Operator::And => truth(a != 0.0 && b != 0.0),
            Operator::Or => truth(a != 0.0 || b != 0.0),
        }
    }
}

// ---------- Cutting the text into tokens ----------

/// A piece of a formula: a number, a name or a symbol.
#[derive(Clone, Debug, PartialEq)]
enum Token {
    Number(f64),
    Name(String),
    Symbol(&'static str),
}

impl fmt::Display for Token {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Token::Number(number) => write!(f, "{number}"),
            Token::Name(name) => write!(f, "{name}"),
            Token::Symbol(symbol) => write!(f, "{symbol}"),
        }
    }
}

/// Symbols as written, and what they mean. Longest first, so that `<=` is not read as `<`.
const SYMBOLS: [(&str, &str); 16] = [
    ("<=", "<="),
    (">=", ">="),
    ("==", "=="),
    ("!=", "!="),
    ("&&", "and"),
    ("||", "or"),
    ("+", "+"),
    ("-", "-"),
    ("*", "*"),
    ("/", "/"),
    ("(", "("),
    (")", ")"),
    (",", ","),
    ("<", "<"),
    (">", ">"),
    ("!", "not"),
];

/// Cuts the text into tokens, each with the position where it starts (1 = first character).
fn tokenize(text: &str) -> Result<Vec<(Token, usize)>, String> {
    let chars: Vec<char> = text.chars().collect();
    let mut tokens = Vec::new();
    let mut i = 0;

    while i < chars.len() {
        let c = chars[i];
        let at = i + 1;

        if c.is_whitespace() {
            i += 1;
        } else if c.is_ascii_digit() {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            let number = word
                .parse::<f64>()
                .map_err(|_| format!("`{word}` at character {at} is not a number"))?;
            tokens.push((Token::Number(number), at));
        } else if c.is_alphabetic() || c == '_' {
            let start = i;
            while i < chars.len()
                && (chars[i].is_alphanumeric() || chars[i] == '_' || chars[i] == '.')
            {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            let token = match word.as_str() {
                "and" => Token::Symbol("and"),
                "or" => Token::Symbol("or"),
                "not" => Token::Symbol("not"),
                _ => Token::Name(word),
            };
            tokens.push((token, at));
        } else {
            let rest: String = chars[i..].iter().collect();
            match SYMBOLS
                .iter()
                .find(|(written, _)| rest.starts_with(written))
            {
                Some((written, meaning)) => {
                    tokens.push((Token::Symbol(meaning), at));
                    i += written.len();
                }
                None => return Err(format!("unexpected `{c}` at character {at}")),
            }
        }
    }
    Ok(tokens)
}

// ---------- Reading the tokens ----------

struct Parser {
    tokens: Vec<(Token, usize)>,
    next: usize,
}

impl Parser {
    fn peek(&self) -> Option<&(Token, usize)> {
        self.tokens.get(self.next)
    }

    /// Moves past `symbol` if it comes next.
    fn eat(&mut self, symbol: &str) -> bool {
        match self.peek() {
            Some((Token::Symbol(found), _)) if *found == symbol => {
                self.next += 1;
                true
            }
            _ => false,
        }
    }

    /// `symbol` must come next.
    fn expect(&mut self, symbol: &str) -> Result<(), String> {
        if self.eat(symbol) {
            return Ok(());
        }
        match self.peek() {
            Some((token, at)) => Err(format!(
                "expected `{symbol}` but found `{token}` at character {at}"
            )),
            None => Err(format!("expected `{symbol}` at the end")),
        }
    }

    // From the loosest operator to the tightest:
    // or, and, not, comparisons, + and -, * and /, unary -, then numbers, names and ( )

    fn or(&mut self) -> Result<Expr, String> {
        let mut left = self.and()?;
        while self.eat("or") {
            let right = self.and()?;
            left = Expr::Binary(Operator::Or, Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn and(&mut self) -> Result<Expr, String> {
        let mut left = self.not()?;
        while self.eat("and") {
            let right = self.not()?;
            left = Expr::Binary(Operator::And, Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn not(&mut self) -> Result<Expr, String> {
        if self.eat("not") {
            return Ok(Expr::Not(Box::new(self.not()?)));
        }
        self.comparison()
    }

    fn comparison(&mut self) -> Result<Expr, String> {
        let left = self.sum()?;
        let comparisons = [
            ("<=", Operator::LessOrEqual),
            (">=", Operator::GreaterOrEqual),
            ("==", Operator::Equal),
            ("!=", Operator::NotEqual),
            ("<", Operator::Less),
            (">", Operator::Greater),
        ];
        for (symbol, operator) in comparisons {
            if self.eat(symbol) {
                let right = self.sum()?;
                return Ok(Expr::Binary(operator, Box::new(left), Box::new(right)));
            }
        }
        Ok(left)
    }

    fn sum(&mut self) -> Result<Expr, String> {
        let mut left = self.product()?;
        loop {
            let operator = if self.eat("+") {
                Operator::Add
            } else if self.eat("-") {
                Operator::Subtract
            } else {
                return Ok(left);
            };
            let right = self.product()?;
            left = Expr::Binary(operator, Box::new(left), Box::new(right));
        }
    }

    fn product(&mut self) -> Result<Expr, String> {
        let mut left = self.unary()?;
        loop {
            let operator = if self.eat("*") {
                Operator::Multiply
            } else if self.eat("/") {
                Operator::Divide
            } else {
                return Ok(left);
            };
            let right = self.unary()?;
            left = Expr::Binary(operator, Box::new(left), Box::new(right));
        }
    }

    fn unary(&mut self) -> Result<Expr, String> {
        if self.eat("-") {
            return Ok(Expr::Negate(Box::new(self.unary()?)));
        }
        self.primary()
    }

    fn primary(&mut self) -> Result<Expr, String> {
        let (token, at) = match self.peek() {
            Some(token) => token.clone(),
            None => return Err("the formula ends too early".to_string()),
        };
        self.next += 1;

        match token {
            Token::Number(number) => Ok(Expr::Number(number)),
            Token::Symbol("(") => {
                let expr = self.or()?;
                self.expect(")")?;
                Ok(expr)
            }
            Token::Name(name) => {
                if self.eat("(") {
                    self.call(&name, at)
                } else {
                    variable(&name, at).map(Expr::Variable)
                }
            }
            Token::Symbol(symbol) => Err(format!("unexpected `{symbol}` at character {at}")),
        }
    }

    /// A function call, after its `(`: `max(0, self.savings - 100)`.
    fn call(&mut self, name: &str, at: usize) -> Result<Expr, String> {
        let function = match name {
            "min" => Function::Min,
            "max" => Function::Max,
            _ => {
                return Err(format!(
                    "unknown function `{name}` at character {at} (known: min, max)"
                ));
            }
        };
        let mut arguments = vec![self.or()?];
        while self.eat(",") {
            arguments.push(self.or()?);
        }
        self.expect(")")?;
        Ok(Expr::Call(function, arguments))
    }
}

/// Reads a name such as `self.wage` as a variable.
fn variable(name: &str, at: usize) -> Result<Variable, String> {
    let (scope_word, field) = match name.split_once('.') {
        Some(parts) => parts,
        None => {
            return Err(format!(
                "`{name}` at character {at} is not a known name: \
                 a name starts with self., target., price. or nation."
            ));
        }
    };
    let scope = match scope_word {
        "self" => Scope::Me,
        "target" => Scope::Target,
        "price" => Scope::Price,
        "nation" => Scope::Nation,
        _ => {
            return Err(format!(
                "`{name}` at character {at}: a name starts with self., target., price. or nation."
            ));
        }
    };
    if field.is_empty() || field.contains('.') {
        return Err(format!("`{name}` at character {at} is not a valid name"));
    }
    Ok(Variable {
        scope,
        name: field.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Computes a formula where every variable is worth 10, except `self.zero`.
    fn compute(text: &str) -> f64 {
        let value = |variable: &Variable| if variable.name == "zero" { 0.0 } else { 10.0 };
        Expr::parse(text).unwrap().eval(&value)
    }

    fn error(text: &str) -> String {
        Expr::parse(text).unwrap_err()
    }

    #[test]
    fn arithmetic_follows_the_usual_order() {
        assert_eq!(compute("1 + 2 * 3"), 7.0);
        assert_eq!(compute("(1 + 2) * 3"), 9.0);
        assert_eq!(compute("10 - 4 - 3"), 3.0);
        assert_eq!(compute("-2 * 3"), -6.0);
        assert_eq!(compute("10 / 4"), 2.5);
        assert_eq!(compute("0.5 * price.bread"), 5.0);
    }

    #[test]
    fn dividing_by_zero_gives_zero() {
        assert_eq!(compute("5 / self.zero"), 0.0);
    }

    #[test]
    fn conditions_are_one_or_zero() {
        assert_eq!(compute("self.age > 5"), 1.0);
        assert_eq!(compute("self.age < 5"), 0.0);
        assert_eq!(compute("self.age >= 10 and target.age == 10"), 1.0);
        assert_eq!(compute("self.zero > 0 or target.age != 3"), 1.0);
        assert_eq!(compute("not self.zero"), 1.0);
        assert_eq!(compute("self.age > 5 && !(self.zero > 1)"), 1.0);
        assert_eq!(compute("1 + 1 > 1 and 2 * 3 == 6"), 1.0);
    }

    #[test]
    fn min_and_max() {
        assert_eq!(compute("max(0, self.savings - 100)"), 0.0);
        assert_eq!(compute("min(3, 1, 2)"), 1.0);
    }

    #[test]
    fn variables_are_read_with_their_scope() {
        let formula =
            Expr::parse("self.wage * 0.1 + target.age + price.bread + nation.year").unwrap();
        let written: Vec<(Scope, &str)> = formula
            .variables()
            .into_iter()
            .map(|variable| (variable.scope, variable.name.as_str()))
            .collect();
        assert_eq!(
            written,
            vec![
                (Scope::Me, "wage"),
                (Scope::Target, "age"),
                (Scope::Price, "bread"),
                (Scope::Nation, "year")
            ]
        );
    }

    #[test]
    fn errors_say_what_and_where() {
        assert_eq!(error("price.bread * * 4"), "unexpected `*` at character 15");
        assert_eq!(error("3 $ 4"), "unexpected `$` at character 3");
        assert_eq!(error("max(1, 2"), "expected `)` at the end");
        assert_eq!(error("(1 + 2"), "expected `)` at the end");
        assert_eq!(error("price.bread 4"), "unexpected `4` at character 13");
        assert_eq!(error("1 +"), "the formula ends too early");
        assert_eq!(
            error("self.wage * 0,2"),
            "unexpected `,` at character 14 (decimals take a dot: 0.2, not 0,2)"
        );
        assert_eq!(
            error("average(1, 2)"),
            "unknown function `average` at character 1 (known: min, max)"
        );
        assert!(error("wage * 2").starts_with("`wage` at character 1 is not a known name"));
        assert!(error("me.wage").starts_with("`me.wage` at character 1: a name starts with"));
    }
}
