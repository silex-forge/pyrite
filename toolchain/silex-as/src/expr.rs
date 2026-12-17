//! Expressions de GNU as : nombres, symboles, `.` (l'emplacement courant)
//! et opérateurs, avec les priorités de GNU as (les opérateurs `* / % << >>`
//! lient plus fort que `| & ^ !`, eux-mêmes plus forts que `+ -` et les
//! comparaisons, puis `&&`, puis `||`).
//!
//! Une expression est analysée en arbre ([`Expr`]) ; sa valeur se calcule
//! quand les symboles qu'elle nomme sont connus ([`Expr::eval`]) : une
//! constante, ou un symbole plus une constante (ce qui devient une
//! relocation).

use std::fmt;

/// Un arbre d'expression.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Expr {
    /// Un nombre.
    Num(i64),
    /// Un symbole (`name`), avec son suffixe éventuel (`@PLT`).
    Sym(String, Option<Modifier>),
    /// Un renvoi à une étiquette numérotée : `7f` (`forward`) ou `7b`.
    Local(u32, bool),
    /// L'emplacement courant, `.`.
    Here,
    /// Opérateur unaire.
    Unary(UnOp, Box<Expr>),
    /// Opérateur binaire.
    Binary(BinOp, Box<Expr>, Box<Expr>),
}

/// Suffixe d'un symbole qui choisit la relocation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Modifier {
    /// `@PLT` : appel par la table des procédures.
    Plt,
    /// `@tpoff` : décalage dans le bloc des variables locales du fil
    /// (modèle « local exec »).
    Tpoff,
}

/// Opérateurs unaires.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnOp {
    Neg,
    Not,
    LogicalNot,
}

/// Opérateurs binaires.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinOp {
    Mul,
    Div,
    Rem,
    Shl,
    Shr,
    Or,
    And,
    Xor,
    OrNot,
    Add,
    Sub,
    Eq,
    Ne,
    Lt,
    Gt,
    Le,
    Ge,
    LogicalAnd,
    LogicalOr,
}

/// La valeur d'une expression : `addend` plus les symboles de `terms`,
/// chacun compté avec son signe (+1 ou -1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Value {
    pub addend: i64,
    pub terms: Vec<(Symbol, i64)>,
    pub modifier: Option<Modifier>,
}

/// Un symbole d'une valeur : nommé, ou un emplacement (étiquette numérotée
/// résolue, ou `.`) donné par son identifiant interne.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Symbol {
    Named(String),
    Anonymous(usize),
}

impl fmt::Display for Symbol {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Symbol::Named(n) => f.write_str(n),
            Symbol::Anonymous(i) => write!(f, "<emplacement {i}>"),
        }
    }
}

impl Value {
    /// Une constante.
    pub fn constant(n: i64) -> Value {
        Value {
            addend: n,
            terms: Vec::new(),
            modifier: None,
        }
    }

    /// La constante, s'il n'y a aucun symbole.
    pub fn as_constant(&self) -> Option<i64> {
        self.terms.is_empty().then_some(self.addend)
    }

    fn add(mut self, other: Value, sign: i64) -> Value {
        self.addend = self.addend.wrapping_add(other.addend.wrapping_mul(sign));
        for (sym, s) in other.terms {
            self.push(sym, s * sign);
        }
        self.modifier = self.modifier.or(other.modifier);
        self
    }

    fn push(&mut self, sym: Symbol, sign: i64) {
        if let Some(pos) = self.terms.iter().position(|(s, _)| *s == sym) {
            self.terms[pos].1 += sign;
            if self.terms[pos].1 == 0 {
                self.terms.remove(pos);
            }
        } else {
            self.terms.push((sym, sign));
        }
    }
}

/// Ce que l'évaluation demande : la valeur d'un symbole nommé (une
/// constante, ou une étiquette), l'emplacement d'une étiquette numérotée
/// et celui de `.`.
pub trait Resolver {
    /// La valeur de `name` : `Some` pour une constante (ou une étiquette
    /// déjà placée, rendue sous forme de symbole), `None` pour un symbole
    /// laissé tel quel (défini plus loin, ou indéfini).
    fn symbol(&self, name: &str) -> Option<Value>;
    /// L'étiquette numérotée `n`, en avant ou en arrière.
    fn local(&self, n: u32, forward: bool) -> Result<Symbol, String>;
    /// L'emplacement courant.
    fn here(&self) -> Result<Symbol, String>;
}

impl Expr {
    /// Calcule la valeur ; les symboles inconnus restent des termes.
    pub fn eval(&self, r: &dyn Resolver) -> Result<Value, String> {
        Ok(match self {
            Expr::Num(n) => Value::constant(*n),
            Expr::Sym(name, modifier) => {
                let mut v = r.symbol(name).unwrap_or_else(|| Value {
                    addend: 0,
                    terms: vec![(Symbol::Named(name.clone()), 1)],
                    modifier: None,
                });
                if modifier.is_some() {
                    v.modifier = *modifier;
                }
                v
            }
            Expr::Local(n, forward) => Value {
                addend: 0,
                terms: vec![(r.local(*n, *forward)?, 1)],
                modifier: None,
            },
            Expr::Here => Value {
                addend: 0,
                terms: vec![(r.here()?, 1)],
                modifier: None,
            },
            Expr::Unary(op, e) => {
                let v = e.eval(r)?;
                match (op, v.as_constant()) {
                    (UnOp::Neg, _) => Value::constant(0).add(v, -1),
                    (UnOp::Not, Some(n)) => Value::constant(!n),
                    (UnOp::LogicalNot, Some(n)) => Value::constant(i64::from(n == 0)),
                    _ => return Err("opération sur un symbole non constant".into()),
                }
            }
            Expr::Binary(op, a, b) => {
                let (a, b) = (a.eval(r)?, b.eval(r)?);
                match op {
                    BinOp::Add => a.add(b, 1),
                    BinOp::Sub => a.add(b, -1),
                    _ => {
                        let (Some(x), Some(y)) = (a.as_constant(), b.as_constant()) else {
                            return Err(format!("opérateur {op:?} sur un symbole non constant"));
                        };
                        Value::constant(binary(*op, x, y)?)
                    }
                }
            }
        })
    }
}

/// Un opérateur binaire sur deux constantes ; les comparaisons rendent -1
/// pour vrai, comme GNU as.
fn binary(op: BinOp, x: i64, y: i64) -> Result<i64, String> {
    let truth = |b: bool| if b { -1 } else { 0 };
    Ok(match op {
        BinOp::Mul => x.wrapping_mul(y),
        BinOp::Div | BinOp::Rem if y == 0 => return Err("division par zéro".into()),
        BinOp::Div => x.wrapping_div(y),
        BinOp::Rem => x.wrapping_rem(y),
        BinOp::Shl => x.checked_shl(u32::try_from(y).unwrap_or(64)).unwrap_or(0),
        BinOp::Shr => x.checked_shr(u32::try_from(y).unwrap_or(64)).unwrap_or(0),
        BinOp::Or => x | y,
        BinOp::And => x & y,
        BinOp::Xor => x ^ y,
        BinOp::OrNot => x | !y,
        BinOp::Add => x.wrapping_add(y),
        BinOp::Sub => x.wrapping_sub(y),
        BinOp::Eq => truth(x == y),
        BinOp::Ne => truth(x != y),
        BinOp::Lt => truth(x < y),
        BinOp::Gt => truth(x > y),
        BinOp::Le => truth(x <= y),
        BinOp::Ge => truth(x >= y),
        BinOp::LogicalAnd => i64::from(x != 0 && y != 0),
        BinOp::LogicalOr => i64::from(x != 0 || y != 0),
    })
}

/// Analyseur d'expressions sur un texte.
pub struct Parser<'a> {
    s: &'a [u8],
    pos: usize,
}

/// Caractères d'un nom de symbole.
pub fn is_symbol_start(c: u8) -> bool {
    c.is_ascii_alphabetic() || c == b'_' || c == b'.' || c == b'$'
}

/// Caractères suivants d'un nom de symbole.
pub fn is_symbol_char(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_' || c == b'.' || c == b'$'
}

impl<'a> Parser<'a> {
    pub fn new(s: &'a str) -> Parser<'a> {
        Parser {
            s: s.as_bytes(),
            pos: 0,
        }
    }

    /// Ce qui reste à lire.
    pub fn rest(&self) -> &'a str {
        std::str::from_utf8(&self.s[self.pos..]).unwrap_or("")
    }

    pub fn skip_ws(&mut self) {
        while self.pos < self.s.len() && self.s[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }

    fn peek(&self) -> Option<u8> {
        self.s.get(self.pos).copied()
    }

    fn eat(&mut self, token: &str) -> bool {
        self.skip_ws();
        if self.s[self.pos..].starts_with(token.as_bytes()) {
            self.pos += token.len();
            true
        } else {
            false
        }
    }

    /// Vrai si tout est lu.
    pub fn at_end(&mut self) -> bool {
        self.skip_ws();
        self.pos >= self.s.len()
    }

    /// Une expression entière.
    pub fn expr(&mut self) -> Result<Expr, String> {
        self.logical_or()
    }

    fn logical_or(&mut self) -> Result<Expr, String> {
        let mut e = self.logical_and()?;
        while self.eat("||") {
            e = Expr::Binary(BinOp::LogicalOr, Box::new(e), Box::new(self.logical_and()?));
        }
        Ok(e)
    }

    fn logical_and(&mut self) -> Result<Expr, String> {
        let mut e = self.additive()?;
        while self.eat("&&") {
            e = Expr::Binary(BinOp::LogicalAnd, Box::new(e), Box::new(self.additive()?));
        }
        Ok(e)
    }

    fn additive(&mut self) -> Result<Expr, String> {
        let mut e = self.bitwise()?;
        loop {
            let op = if self.eat("==") {
                BinOp::Eq
            } else if self.eat("!=") || self.eat("<>") {
                BinOp::Ne
            } else if self.eat("<=") {
                BinOp::Le
            } else if self.eat(">=") {
                BinOp::Ge
            } else if self.peek_op("<", "<") {
                BinOp::Lt
            } else if self.peek_op(">", ">") {
                BinOp::Gt
            } else if self.eat("+") {
                BinOp::Add
            } else if self.eat("-") {
                BinOp::Sub
            } else {
                return Ok(e);
            };
            e = Expr::Binary(op, Box::new(e), Box::new(self.bitwise()?));
        }
    }

    /// Lit `op` s'il n'est pas suivi de `unless` (`<` mais pas `<<`).
    fn peek_op(&mut self, op: &str, unless: &str) -> bool {
        self.skip_ws();
        let rest = &self.s[self.pos..];
        if rest.starts_with(op.as_bytes()) && !rest[op.len()..].starts_with(unless.as_bytes()) {
            self.pos += op.len();
            true
        } else {
            false
        }
    }

    fn bitwise(&mut self) -> Result<Expr, String> {
        let mut e = self.multiplicative()?;
        loop {
            let op = if self.peek_op("|", "|") {
                BinOp::Or
            } else if self.peek_op("&", "&") {
                BinOp::And
            } else if self.eat("^") {
                BinOp::Xor
            } else if self.peek_op("!", "=") {
                BinOp::OrNot
            } else {
                return Ok(e);
            };
            e = Expr::Binary(op, Box::new(e), Box::new(self.multiplicative()?));
        }
    }

    fn multiplicative(&mut self) -> Result<Expr, String> {
        let mut e = self.unary()?;
        loop {
            let op = if self.eat("*") {
                BinOp::Mul
            } else if self.eat("/") {
                BinOp::Div
            } else if self.eat("%") {
                BinOp::Rem
            } else if self.eat("<<") {
                BinOp::Shl
            } else if self.eat(">>") {
                BinOp::Shr
            } else {
                return Ok(e);
            };
            e = Expr::Binary(op, Box::new(e), Box::new(self.unary()?));
        }
    }

    fn unary(&mut self) -> Result<Expr, String> {
        if self.eat("-") {
            return Ok(Expr::Unary(UnOp::Neg, Box::new(self.unary()?)));
        }
        if self.eat("+") {
            return self.unary();
        }
        if self.eat("~") {
            return Ok(Expr::Unary(UnOp::Not, Box::new(self.unary()?)));
        }
        if self.eat("!") {
            return Ok(Expr::Unary(UnOp::LogicalNot, Box::new(self.unary()?)));
        }
        self.primary()
    }

    fn primary(&mut self) -> Result<Expr, String> {
        self.skip_ws();
        let Some(c) = self.peek() else {
            return Err("expression attendue".into());
        };
        if c == b'(' {
            self.pos += 1;
            let e = self.expr()?;
            if !self.eat(")") {
                return Err("`)` attendue".into());
            }
            return Ok(e);
        }
        if c.is_ascii_digit() {
            return self.number();
        }
        if c == b'\'' {
            let ch = *self.s.get(self.pos + 1).ok_or("caractère attendu")?;
            self.pos += 2;
            // `'c'` ou `'c` : la fermeture est facultative.
            if self.peek() == Some(b'\'') {
                self.pos += 1;
            }
            return Ok(Expr::Num(i64::from(ch)));
        }
        if c == b'"' {
            let name = self.quoted()?;
            return Ok(Expr::Sym(name, self.modifier()?));
        }
        if c == b'.' && !self.s.get(self.pos + 1).is_some_and(|&c| is_symbol_char(c)) {
            self.pos += 1;
            return Ok(Expr::Here);
        }
        if is_symbol_start(c) {
            let name = self.symbol_name();
            return Ok(Expr::Sym(name, self.modifier()?));
        }
        Err(format!("expression attendue, trouvé `{}`", self.rest()))
    }

    /// Un nom de symbole (le premier caractère est déjà vérifié).
    pub fn symbol_name(&mut self) -> String {
        let start = self.pos;
        while self.peek().is_some_and(is_symbol_char) {
            self.pos += 1;
        }
        String::from_utf8_lossy(&self.s[start..self.pos]).into_owned()
    }

    /// Un nom entre guillemets.
    pub fn quoted(&mut self) -> Result<String, String> {
        self.pos += 1;
        let mut out = Vec::new();
        loop {
            match self.peek() {
                None => return Err("nom entre guillemets non fermé".into()),
                Some(b'"') => {
                    self.pos += 1;
                    break;
                }
                Some(b'\\') => {
                    out.push(*self.s.get(self.pos + 1).ok_or("échappement tronqué")?);
                    self.pos += 2;
                }
                Some(c) => {
                    out.push(c);
                    self.pos += 1;
                }
            }
        }
        String::from_utf8(out).map_err(|_| "nom qui n'est pas de l'UTF-8".into())
    }

    fn modifier(&mut self) -> Result<Option<Modifier>, String> {
        if self.peek() != Some(b'@') {
            return Ok(None);
        }
        self.pos += 1;
        let start = self.pos;
        while self.peek().is_some_and(|c| c.is_ascii_alphanumeric()) {
            self.pos += 1;
        }
        match &self.s[start..self.pos] {
            b"PLT" | b"plt" => Ok(Some(Modifier::Plt)),
            b"tpoff" | b"TPOFF" => Ok(Some(Modifier::Tpoff)),
            other => Err(format!(
                "suffixe de symbole `@{}` non pris en charge",
                String::from_utf8_lossy(other)
            )),
        }
    }

    fn number(&mut self) -> Result<Expr, String> {
        let start = self.pos;
        while self.peek().is_some_and(|c| c.is_ascii_alphanumeric()) {
            self.pos += 1;
        }
        let text = std::str::from_utf8(&self.s[start..self.pos]).unwrap_or("");
        let lower = text.to_ascii_lowercase();
        // `7f`, `7b` : étiquettes numérotées.
        if let Some(digits) = lower.strip_suffix('f').or_else(|| lower.strip_suffix('b'))
            && !digits.is_empty()
            && digits.bytes().all(|c| c.is_ascii_digit())
            && !lower.starts_with("0x")
            && !lower.starts_with("0b")
        {
            let n = digits
                .parse()
                .map_err(|_| format!("étiquette `{text}` trop grande"))?;
            return Ok(Expr::Local(n, lower.ends_with('f')));
        }
        let parsed = if let Some(hex) = lower.strip_prefix("0x") {
            u64::from_str_radix(hex, 16)
        } else if let Some(bin) = lower.strip_prefix("0b") {
            u64::from_str_radix(bin, 2)
        } else if lower.len() > 1 && lower.starts_with('0') {
            u64::from_str_radix(&lower[1..], 8)
        } else {
            lower.parse::<u64>()
        };
        parsed
            .map(|n| Expr::Num(n as i64))
            .map_err(|_| format!("nombre invalide `{text}`"))
    }
}

/// Analyse une expression complète.
pub fn parse(text: &str) -> Result<Expr, String> {
    let mut p = Parser::new(text);
    let e = p.expr()?;
    if !p.at_end() {
        return Err(format!("texte en trop après l'expression : `{}`", p.rest()));
    }
    Ok(e)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Consts;

    impl Resolver for Consts {
        fn symbol(&self, name: &str) -> Option<Value> {
            (name == "dix").then(|| Value::constant(10))
        }
        fn local(&self, n: u32, forward: bool) -> Result<Symbol, String> {
            Ok(Symbol::Anonymous(n as usize * 2 + usize::from(forward)))
        }
        fn here(&self) -> Result<Symbol, String> {
            Ok(Symbol::Anonymous(999))
        }
    }

    fn eval(text: &str) -> Value {
        parse(text).unwrap().eval(&Consts).unwrap()
    }

    #[test]
    fn priorites_de_gnu_as() {
        // `<<` lie plus fort que `|`, lui-même plus fort que `+`.
        assert_eq!(eval("1 + 2 * 3").as_constant(), Some(7));
        assert_eq!(eval("1 | 1 << 4 + 1").as_constant(), Some(18));
        assert_eq!(eval("(1 << 12) - 1").as_constant(), Some(4095));
        assert_eq!(eval("-dix + 0x20").as_constant(), Some(22));
        assert_eq!(eval("010").as_constant(), Some(8));
        assert_eq!(eval("0b101").as_constant(), Some(5));
        assert_eq!(eval("'a'").as_constant(), Some(97));
        assert_eq!(eval("3 == 3").as_constant(), Some(-1));
        assert_eq!(eval("1 && 0").as_constant(), Some(0));
    }

    #[test]
    fn symboles_et_etiquettes() {
        let v = eval("fin - debut + 4");
        assert_eq!(v.addend, 4);
        assert_eq!(v.terms.len(), 2);
        let v = eval("7f");
        assert_eq!(v.terms, vec![(Symbol::Anonymous(15), 1)]);
        let v = eval(".-x");
        assert_eq!(v.terms.len(), 2);
        let v = eval("x - x");
        assert_eq!(v.as_constant(), Some(0));
        assert_eq!(eval("puts@PLT").modifier, Some(Modifier::Plt));
    }

    #[test]
    fn erreurs() {
        assert!(parse("1 +").is_err());
        assert!(parse("0xZZ").is_err());
        assert!(parse("x * 2").unwrap().eval(&Consts).is_err());
        assert!(parse("1 / 0").unwrap().eval(&Consts).is_err());
        assert!(parse("x@GOT").is_err());
    }
}
