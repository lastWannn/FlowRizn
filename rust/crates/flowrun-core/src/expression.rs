//! Expression AST and recursive-descent parser, ported from
//! `ast/expression.scala` and `parse/expressionParser.scala`.
//!
//! ```text
//! expression          -> boolOrComparison ("||" boolOrComparison)* ;
//! boolOrComparison    -> boolAndComparison ("&&" boolAndComparison)* ;
//! boolAndComparison   -> numComparison (("!=" | "==") numComparison)* ;
//! numComparison       -> term (("<" | ">" | "<=" | ">=") term)? ;
//! term                -> factor (("+" | "-") factor)* ;
//! factor              -> unary (("*" | "/" | "%") unary)* ;
//! unary               -> ("!" | "-") unary | atom ;
//! atom                -> NUMBER | STRING | "true" | "false"
//!                      | ID | ID[expression] | ID[expression][expression]
//!                      | ID("(" [expression ("," expression)*] ")")
//!                      | "(" expression ")" ;
//! ```
//!
//! The shape mirrors the Scala classes one-for-one (same nesting, same
//! operator placement) so a ported code generator or interpreter can walk it
//! identically. Deliberate quirks kept from the original:
//! - comparison chains are single (`a < b < c` is a parse error),
//! - `!`/`-` are the only prefix operators (no unary `+`),
//! - integer literals must fit in `i32`.

use crate::errors::FlowRunError;
use crate::lexer::{lex, Token, TokenType};

/// A full expression: one or more `||`-separated operands.
#[derive(Debug, Clone, PartialEq)]
pub struct Expression {
    pub bool_or_comparison: BoolOrComparison,
    pub bool_or_comparisons: Vec<BoolOrComparison>,
}

impl Expression {
    /// Every atom in source order, mirroring `Expression.collectAtoms`.
    pub fn collect_atoms(&self) -> Vec<&Atom> {
        let mut out = Vec::new();
        self.bool_or_comparison.collect_atoms(&mut out);
        for e in &self.bool_or_comparisons {
            e.collect_atoms(&mut out);
        }
        out
    }
}

impl Expression {
    /// Replace the `index`-th atom in source order with a value literal.
    ///
    /// Used when resuming an expression whose `index`-th atom was a user
    /// function call that has now produced a value: the call site is addressable
    /// by atom index, so the tree is rebuilt with the answer in place.
    pub fn replace_atom_with_value(&mut self, index: usize, value: &crate::value::Value) {
        use crate::value::Value;
        let literal = match value {
            Value::Integer(v) => Atom::IntegerLit(*v as i64),
            Value::Real(v) => Atom::RealLit(*v),
            Value::String(v) => Atom::StringLit(v.clone()),
            Value::Boolean(true) => Atom::TrueLit,
            Value::Boolean(false) => Atom::FalseLit,
            // Arrays/matrices/Void cannot appear as an atom literal; leaving the
            // atom untouched makes the evaluator report the usual type error.
            _ => return,
        };
        let mut counter = 0usize;
        if replace_in_or(&mut self.bool_or_comparison, index, &mut counter, &literal) {
            return;
        }
        for e in &mut self.bool_or_comparisons {
            if replace_in_or(e, index, &mut counter, &literal) {
                return;
            }
        }
    }
}

fn replace_in_or(
    e: &mut BoolOrComparison,
    target: usize,
    counter: &mut usize,
    literal: &Atom,
) -> bool {
    if replace_in_and(&mut e.bool_and_comparison, target, counter, literal) {
        return true;
    }
    for cmp in &mut e.bool_and_comparisons {
        if replace_in_and(cmp, target, counter, literal) {
            return true;
        }
    }
    false
}

fn replace_in_and(
    e: &mut BoolAndComparison,
    target: usize,
    counter: &mut usize,
    literal: &Atom,
) -> bool {
    if replace_in_num(&mut e.num_comparison, target, counter, literal) {
        return true;
    }
    for cmp in &mut e.num_comparisons {
        if replace_in_num(&mut cmp.num_comparison, target, counter, literal) {
            return true;
        }
    }
    false
}

fn replace_in_num(
    e: &mut NumComparison,
    target: usize,
    counter: &mut usize,
    literal: &Atom,
) -> bool {
    if replace_in_term(&mut e.term, target, counter, literal) {
        return true;
    }
    if let Some(opt) = &mut e.terms {
        if replace_in_term(&mut opt.term, target, counter, literal) {
            return true;
        }
    }
    false
}

fn replace_in_term(e: &mut Term, target: usize, counter: &mut usize, literal: &Atom) -> bool {
    if replace_in_factor(&mut e.factor, target, counter, literal) {
        return true;
    }
    for opt in &mut e.factors {
        if replace_in_factor(&mut opt.factor, target, counter, literal) {
            return true;
        }
    }
    false
}

fn replace_in_factor(e: &mut Factor, target: usize, counter: &mut usize, literal: &Atom) -> bool {
    if replace_in_unary(&mut e.unary, target, counter, literal) {
        return true;
    }
    for opt in &mut e.unaries {
        if replace_in_unary(&mut opt.unary, target, counter, literal) {
            return true;
        }
    }
    false
}

fn replace_in_unary(e: &mut Unary, target: usize, counter: &mut usize, literal: &Atom) -> bool {
    match e {
        Unary::Prefixed { unary, .. } => replace_in_unary(unary, target, counter, literal),
        Unary::Simple(atom) => {
            let hit = *counter == target;
            *counter += 1;
            if hit {
                *atom = literal.clone();
            }
            hit
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct BoolOrComparison {
    pub bool_and_comparison: BoolAndComparison,
    pub bool_and_comparisons: Vec<BoolAndComparison>,
}

impl BoolOrComparison {
    fn collect_atoms<'a>(&'a self, out: &mut Vec<&'a Atom>) {
        self.bool_and_comparison.collect_atoms(out);
        for e in &self.bool_and_comparisons {
            e.collect_atoms(out);
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct BoolAndComparison {
    pub num_comparison: NumComparison,
    pub num_comparisons: Vec<NumComparisonOpt>,
}

impl BoolAndComparison {
    fn collect_atoms<'a>(&'a self, out: &mut Vec<&'a Atom>) {
        self.num_comparison.collect_atoms(out);
        for e in &self.num_comparisons {
            e.collect_atoms(out);
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct NumComparison {
    pub term: Term,
    pub terms: Option<TermOpt>,
}

impl NumComparison {
    fn collect_atoms<'a>(&'a self, out: &mut Vec<&'a Atom>) {
        self.term.collect_atoms(out);
        if let Some(t) = &self.terms {
            t.collect_atoms(out);
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct NumComparisonOpt {
    pub op: Token,
    pub num_comparison: NumComparison,
}

impl NumComparisonOpt {
    fn collect_atoms<'a>(&'a self, out: &mut Vec<&'a Atom>) {
        self.num_comparison.collect_atoms(out);
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Term {
    pub factor: Factor,
    pub factors: Vec<FactorOpt>,
}

impl Term {
    fn collect_atoms<'a>(&'a self, out: &mut Vec<&'a Atom>) {
        self.factor.collect_atoms(out);
        for f in &self.factors {
            f.collect_atoms(out);
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TermOpt {
    pub op: Token,
    pub term: Term,
}

impl TermOpt {
    fn collect_atoms<'a>(&'a self, out: &mut Vec<&'a Atom>) {
        self.term.collect_atoms(out);
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Factor {
    pub unary: Unary,
    pub unaries: Vec<UnaryOpt>,
}

impl Factor {
    fn collect_atoms<'a>(&'a self, out: &mut Vec<&'a Atom>) {
        self.unary.collect_atoms(out);
        for u in &self.unaries {
            u.collect_atoms(out);
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct FactorOpt {
    pub op: Token,
    pub factor: Factor,
}

impl FactorOpt {
    fn collect_atoms<'a>(&'a self, out: &mut Vec<&'a Atom>) {
        self.factor.collect_atoms(out);
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Unary {
    Prefixed { op: Token, unary: Box<Unary> },
    Simple(Atom),
}

impl Unary {
    fn collect_atoms<'a>(&'a self, out: &mut Vec<&'a Atom>) {
        match self {
            Unary::Prefixed { unary, .. } => unary.collect_atoms(out),
            Unary::Simple(atom) => out.push(atom),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct UnaryOpt {
    pub op: Token,
    pub unary: Unary,
}

impl UnaryOpt {
    fn collect_atoms<'a>(&'a self, out: &mut Vec<&'a Atom>) {
        self.unary.collect_atoms(out);
    }
}

/// Leaf of an expression tree, mirroring `ast.Atom`.
#[derive(Debug, Clone, PartialEq)]
pub enum Atom {
    IntegerLit(i64),
    RealLit(f64),
    StringLit(String),
    Identifier(String),
    ArrayIndexAccess {
        name: String,
        index_expr: Box<Expression>,
    },
    MatrixIndexAccess {
        name: String,
        index_expr1: Box<Expression>,
        index_expr2: Box<Expression>,
    },
    TrueLit,
    FalseLit,
    Parens(Box<Expression>),
    FunctionCall {
        name: String,
        arguments: Vec<Expression>,
    },
    /// Struct field access (`m.nama`, `mhs[i].nilai`, `m.alamat.kota`).
    FieldAccess {
        target: Box<Atom>,
        field: String,
    },
    /// Chained indexing on any expression (`m.nilaiTugas[0]`, `mapKeys(m)[0]`).
    IndexExpr {
        target: Box<Atom>,
        index_expr: Box<Expression>,
    },
}

/// Parse expression text, the equivalent of `parseExpr(nodeId, str)`.
///
/// `node_id` is only used in the error to identify the owning statement, like
/// the Scala `ParseException`.
pub fn parse_expression(node_id: &str, input: &str) -> Result<Expression, FlowRunError> {
    let tokens = lex(input)?;
    // Reject hostile nesting before descending through the recursive-descent
    // parser. Checking only inside `expression()` happens after several parser
    // frames have already been pushed for every nesting level.
    let mut nesting = 0usize;
    for token in &tokens {
        match token.tpe {
            TokenType::LeftParen | TokenType::LeftBracket => {
                nesting += 1;
                if nesting > MAX_DEPTH {
                    return Err(FlowRunError::Expr(format!(
                        "Expression nested too deeply (limit {MAX_DEPTH}) (node {node_id})"
                    )));
                }
            }
            TokenType::RightParen | TokenType::RightBracket => {
                nesting = nesting.saturating_sub(1);
            }
            _ => {}
        }
    }
    let mut parser = Parser {
        tokens,
        index: 0,
        depth: 0,
    };
    let parsed = parser.expression().map_err(|e| annotate(e, node_id))?;
    let lookahead = parser.lookahead();
    if lookahead.tpe != TokenType::Eof {
        let msg = format!(
            "Expected end of input but found '{}' at index {}",
            lookahead.text, lookahead.pos
        );
        return Err(FlowRunError::Expr(format!("{msg} (node {node_id})")));
    }
    Ok(parsed)
}

fn annotate(err: FlowRunError, node_id: &str) -> FlowRunError {
    match err {
        FlowRunError::Expr(m) => FlowRunError::Expr(format!("{m} (node {node_id})")),
        other => other,
    }
}

/// Nesting limit so hostile input cannot overflow the stack.
///
/// Each parenthesis level costs eight parser frames (expression, comparisons,
/// term, factor, unary, atom), so the limit is well below what a stack can take
/// while staying far above any hand-written FlowRun expression.
pub const MAX_DEPTH: usize = 64;

struct Parser {
    tokens: Vec<Token>,
    index: usize,
    depth: usize,
}

impl Parser {
    fn lookahead(&self) -> &Token {
        &self.tokens[self.index.min(self.tokens.len() - 1)]
    }

    fn eat(&mut self, expected: TokenType) -> Result<Token, FlowRunError> {
        let tok = self.lookahead().clone();
        if tok.tpe != expected {
            return Err(FlowRunError::Expr(format!(
                "Expected: {expected}, got: {} at position {}",
                tok.tpe, tok.pos
            )));
        }
        if self.index + 1 < self.tokens.len() {
            self.index += 1;
        }
        Ok(tok)
    }

    fn expression(&mut self) -> Result<Expression, FlowRunError> {
        self.enter()?;
        let bool_or_comparison = self.bool_or_comparison()?;
        let mut bool_or_comparisons = Vec::new();
        while self.lookahead().tpe == TokenType::Or {
            self.eat(TokenType::Or)?;
            bool_or_comparisons.push(self.bool_or_comparison()?);
        }
        self.depth -= 1;
        Ok(Expression {
            bool_or_comparison,
            bool_or_comparisons,
        })
    }

    fn enter(&mut self) -> Result<(), FlowRunError> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(FlowRunError::Expr(format!(
                "Expression nested too deeply (limit {MAX_DEPTH})"
            )));
        }
        Ok(())
    }

    fn bool_or_comparison(&mut self) -> Result<BoolOrComparison, FlowRunError> {
        let bool_and_comparison = self.bool_and_comparison()?;
        let mut bool_and_comparisons = Vec::new();
        while self.lookahead().tpe == TokenType::And {
            self.eat(TokenType::And)?;
            bool_and_comparisons.push(self.bool_and_comparison()?);
        }
        Ok(BoolOrComparison {
            bool_and_comparison,
            bool_and_comparisons,
        })
    }

    fn bool_and_comparison(&mut self) -> Result<BoolAndComparison, FlowRunError> {
        let num_comparison = self.num_comparison()?;
        let mut num_comparisons = Vec::new();
        while matches!(
            self.lookahead().tpe,
            TokenType::EqualsEquals | TokenType::NotEquals
        ) {
            let op = self.eat(self.lookahead().tpe)?;
            num_comparisons.push(NumComparisonOpt {
                op,
                num_comparison: self.num_comparison()?,
            });
        }
        Ok(BoolAndComparison {
            num_comparison,
            num_comparisons,
        })
    }

    fn num_comparison(&mut self) -> Result<NumComparison, FlowRunError> {
        let term = self.term()?;
        let terms = if matches!(
            self.lookahead().tpe,
            TokenType::Gt | TokenType::GtEq | TokenType::Lt | TokenType::LtEq
        ) {
            let op = self.eat(self.lookahead().tpe)?;
            Some(TermOpt {
                op,
                term: self.term()?,
            })
        } else {
            None
        };
        Ok(NumComparison { term, terms })
    }

    fn term(&mut self) -> Result<Term, FlowRunError> {
        let factor = self.factor()?;
        let mut factors = Vec::new();
        while matches!(self.lookahead().tpe, TokenType::Plus | TokenType::Minus) {
            let op = self.eat(self.lookahead().tpe)?;
            factors.push(FactorOpt {
                op,
                factor: self.factor()?,
            });
        }
        Ok(Term { factor, factors })
    }

    fn factor(&mut self) -> Result<Factor, FlowRunError> {
        let unary = self.unary()?;
        let mut unaries = Vec::new();
        while matches!(
            self.lookahead().tpe,
            TokenType::Times | TokenType::Div | TokenType::Mod
        ) {
            let op = self.eat(self.lookahead().tpe)?;
            unaries.push(UnaryOpt {
                op,
                unary: self.unary()?,
            });
        }
        Ok(Factor { unary, unaries })
    }

    fn unary(&mut self) -> Result<Unary, FlowRunError> {
        match self.lookahead().tpe {
            TokenType::Not | TokenType::Minus => {
                let op = self.eat(self.lookahead().tpe)?;
                Ok(Unary::Prefixed {
                    op,
                    unary: Box::new(self.unary()?),
                })
            }
            _ => Ok(Unary::Simple(self.atom()?)),
        }
    }

    fn atom(&mut self) -> Result<Atom, FlowRunError> {
        let mut base = self.primary_atom()?;
        loop {
            match self.lookahead().tpe {
                TokenType::Dot => {
                    self.eat(TokenType::Dot)?;
                    let field = self.eat(TokenType::Identifier)?;
                    base = Atom::FieldAccess {
                        target: Box::new(base),
                        field: field.text,
                    };
                }
                TokenType::LeftBracket => {
                    self.eat(TokenType::LeftBracket)?;
                    let index_expr = self.expression()?;
                    self.eat(TokenType::RightBracket)?;
                    base = Atom::IndexExpr {
                        target: Box::new(base),
                        index_expr: Box::new(index_expr),
                    };
                }
                _ => break,
            }
        }
        Ok(base)
    }

    fn primary_atom(&mut self) -> Result<Atom, FlowRunError> {
        let tok = self.lookahead().clone();
        match tok.tpe {
            TokenType::True => {
                self.eat(TokenType::True)?;
                Ok(Atom::TrueLit)
            }
            TokenType::False => {
                self.eat(TokenType::False)?;
                Ok(Atom::FalseLit)
            }
            TokenType::Integer => {
                let num = self.eat(TokenType::Integer)?;
                let value: i64 = num
                    .text
                    .parse()
                    .map_err(|_| FlowRunError::Expr(format!("Invalid integer '{}'", num.text)))?;
                if i32::try_from(value).is_err() {
                    return Err(FlowRunError::Expr(format!(
                        "Integer out of range[-2147483648,2147483647]: {}",
                        num.text
                    )));
                }
                Ok(Atom::IntegerLit(value))
            }
            TokenType::Real => {
                let num = self.eat(TokenType::Real)?;
                let value: f64 = num
                    .text
                    .parse()
                    .map_err(|_| FlowRunError::Expr(format!("Invalid real '{}'", num.text)))?;
                Ok(Atom::RealLit(value))
            }
            TokenType::String => {
                let s = self.eat(TokenType::String)?;
                Ok(Atom::StringLit(s.text))
            }
            TokenType::Identifier => {
                let id = self.eat(TokenType::Identifier)?;
                match self.lookahead().tpe {
                    TokenType::LeftParen => {
                        self.eat(TokenType::LeftParen)?;
                        let mut arguments = Vec::new();
                        if self.lookahead().tpe == TokenType::RightParen {
                            self.eat(TokenType::RightParen)?;
                        } else {
                            arguments.push(self.expression()?);
                            while self.lookahead().tpe == TokenType::Comma {
                                self.eat(TokenType::Comma)?;
                                arguments.push(self.expression()?);
                            }
                            self.eat(TokenType::RightParen)?;
                        }
                        Ok(Atom::FunctionCall {
                            name: id.text,
                            arguments,
                        })
                    }
                    TokenType::LeftBracket => {
                        self.eat(TokenType::LeftBracket)?;
                        let index_expr1 = self.expression()?;
                        self.eat(TokenType::RightBracket)?;
                        if self.lookahead().tpe == TokenType::LeftBracket {
                            self.eat(TokenType::LeftBracket)?;
                            let index_expr2 = self.expression()?;
                            self.eat(TokenType::RightBracket)?;
                            Ok(Atom::MatrixIndexAccess {
                                name: id.text,
                                index_expr1: Box::new(index_expr1),
                                index_expr2: Box::new(index_expr2),
                            })
                        } else {
                            Ok(Atom::ArrayIndexAccess {
                                name: id.text,
                                index_expr: Box::new(index_expr1),
                            })
                        }
                    }
                    _ => Ok(Atom::Identifier(id.text)),
                }
            }
            TokenType::LeftParen => {
                self.eat(TokenType::LeftParen)?;
                let inner = self.expression()?;
                self.eat(TokenType::RightParen)?;
                Ok(Atom::Parens(Box::new(inner)))
            }
            TokenType::Eof => Err(FlowRunError::Expr(format!(
                "Unexpected end of input at index {}",
                tok.pos
            ))),
            _ => Err(FlowRunError::Expr(format!(
                "Unexpected symbol '{}' found at index {}",
                tok.text, tok.pos
            ))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one_atom(input: &str) -> Atom {
        let e = parse_expression("n1", input).unwrap();
        assert!(e.bool_or_comparisons.is_empty());
        let atoms = e.collect_atoms();
        assert_eq!(atoms.len(), 1, "expected a single atom in {input:?}");
        atoms[0].clone()
    }

    #[test]
    fn parses_integer_and_real_literals() {
        assert_eq!(one_atom("42"), Atom::IntegerLit(42));
        assert_eq!(one_atom("3.5"), Atom::RealLit(3.5));
        assert_eq!(one_atom("0"), Atom::IntegerLit(0));
    }

    #[test]
    fn parses_negated_integer_via_prefix_minus() {
        let e = parse_expression("n1", "-7").unwrap();
        let unary = &e
            .bool_or_comparison
            .bool_and_comparison
            .num_comparison
            .term
            .factor
            .unary;
        match unary {
            Unary::Prefixed { op, unary } => {
                assert_eq!(op.tpe, TokenType::Minus);
                assert_eq!(**unary, Unary::Simple(Atom::IntegerLit(7)));
            }
            other => panic!("expected prefix minus, got {other:?}"),
        }
    }

    #[test]
    fn multiplication_binds_tighter_than_addition() {
        // 1 + 2 * 3 -> Term{ factor:1, factors:[ +(Term{ factor:2, (*3) }) ] }
        let e = parse_expression("n1", "1 + 2 * 3").unwrap();
        let term = &e.bool_or_comparison.bool_and_comparison.num_comparison.term;
        assert_eq!(term.factor.unary, Unary::Simple(Atom::IntegerLit(1)));
        assert_eq!(term.factors.len(), 1);
        assert_eq!(term.factors[0].op.tpe, TokenType::Plus);
        let rhs = &term.factors[0].factor;
        assert_eq!(rhs.unary, Unary::Simple(Atom::IntegerLit(2)));
        assert_eq!(rhs.unaries.len(), 1);
        assert_eq!(rhs.unaries[0].op.tpe, TokenType::Times);
    }

    #[test]
    fn parenthesised_expression_overrides_precedence() {
        let e = parse_expression("n1", "(1 + 2) * 3").unwrap();
        let factor = &e
            .bool_or_comparison
            .bool_and_comparison
            .num_comparison
            .term
            .factor;
        match &factor.unary {
            Unary::Simple(Atom::Parens(inner)) => {
                assert_eq!(
                    inner
                        .bool_or_comparison
                        .bool_and_comparison
                        .num_comparison
                        .term
                        .factors
                        .len(),
                    1
                );
            }
            other => panic!("expected parens, got {other:?}"),
        }
        assert_eq!(factor.unaries.len(), 1);
        assert_eq!(factor.unaries[0].op.tpe, TokenType::Times);
    }

    #[test]
    fn parses_comparisons_and_boolean_chain() {
        // `a >= 1 && b != 2 || !c`
        //   Expression[ BoolOrComparison[ BoolAndComparison[ NumComparison(a >= 1) ], BoolAndComparison[ NumComparison(b) != NumComparison(2) ] ] ]
        let e = parse_expression("n1", "a >= 1 && b != 2 || !c").unwrap();
        assert_eq!(e.bool_or_comparisons.len(), 1, "one || operand");
        let left = &e.bool_or_comparison;
        assert_eq!(
            left.bool_and_comparison
                .num_comparison
                .terms
                .as_ref()
                .unwrap()
                .op
                .tpe,
            TokenType::GtEq
        );
        assert_eq!(left.bool_and_comparisons.len(), 1, "one && operand");
        let and_rhs = &left.bool_and_comparisons[0];
        assert_eq!(
            and_rhs.num_comparisons[0].op.tpe,
            TokenType::NotEquals,
            "== / != chains live in boolAndComparison"
        );
    }

    #[test]
    fn parses_function_calls_with_arguments() {
        match one_atom("max(1, 2 + 3)") {
            Atom::FunctionCall { name, arguments } => {
                assert_eq!(name, "max");
                assert_eq!(arguments.len(), 2);
                assert_eq!(arguments[0].collect_atoms(), vec![&Atom::IntegerLit(1)]);
                assert_eq!(arguments[1].collect_atoms().len(), 2);
            }
            other => panic!("expected a function call, got {other:?}"),
        }
        assert_eq!(
            one_atom("readInput()"),
            Atom::FunctionCall {
                name: "readInput".into(),
                arguments: vec![]
            }
        );
    }

    #[test]
    fn parses_array_and_matrix_index_access() {
        match one_atom("a[0]") {
            Atom::ArrayIndexAccess { name, index_expr } => {
                assert_eq!(name, "a");
                assert_eq!(index_expr.collect_atoms()[0], &Atom::IntegerLit(0));
            }
            other => panic!("expected array access, got {other:?}"),
        }
        match one_atom("m[1][i + 1]") {
            Atom::MatrixIndexAccess {
                name,
                index_expr1,
                index_expr2,
            } => {
                assert_eq!(name, "m");
                assert_eq!(index_expr1.collect_atoms()[0], &Atom::IntegerLit(1));
                assert_eq!(index_expr2.collect_atoms().len(), 2);
            }
            other => panic!("expected matrix access, got {other:?}"),
        }
    }

    #[test]
    fn parses_string_and_boolean_literals() {
        assert_eq!(
            one_atom(r#""hi there""#),
            Atom::StringLit("hi there".into())
        );
        assert_eq!(one_atom("true"), Atom::TrueLit);
        assert_eq!(one_atom("false"), Atom::FalseLit);
    }

    #[test]
    fn rejects_trailing_tokens() {
        let e = parse_expression("n7", "1 2").unwrap_err();
        let msg = e.to_string();
        assert!(msg.contains("Expected end of input"), "{msg}");
        assert!(msg.contains("node n7"), "{msg}");
    }

    #[test]
    fn rejects_chained_comparison_like_the_original() {
        // Scala's numComparisons() allows at most one comparison operator.
        let e = parse_expression("n1", "1 < 2 < 3").unwrap_err();
        assert!(e.to_string().contains("Expected end of input"), "{e}");
    }

    #[test]
    fn rejects_integer_out_of_i32_range() {
        let e = parse_expression("n1", "2147483648").unwrap_err();
        assert!(
            e.to_string()
                .contains("Integer out of range[-2147483648,2147483647]"),
            "{e}"
        );
    }

    #[test]
    fn rejects_empty_input() {
        let e = parse_expression("n1", "").unwrap_err();
        assert!(e.to_string().contains("Unexpected end of input"), "{e}");
    }

    #[test]
    fn rejects_deeply_nested_input_without_overflowing_the_stack() {
        let input = format!("{}1{}", "(".repeat(200), ")".repeat(200));
        let e = parse_expression("n1", &input).unwrap_err();
        assert!(e.to_string().contains("nested too deeply"), "{e}");
    }

    #[test]
    fn parses_realistic_flowrun_expressions() {
        for src in [
            "i + 1",
            "n - i",
            "next",
            "a + b",
            "sqrt(x * x + y * y)",
            "abs(a - b) < 0.0001",
            "\"Hasil: \" + hasil",
            "a[i] + b[i]",
            "m[i][j] * 2",
            "i <= n && n > 0",
            "!(flag || other)",
            "length(arr) - 1",
        ] {
            let parsed = parse_expression("n1", src);
            assert!(parsed.is_ok(), "failed to parse {src:?}: {parsed:?}");
        }
    }
}
