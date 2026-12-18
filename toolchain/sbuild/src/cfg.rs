//! Les conditions de plateforme des dépendances (`[target.'cfg(…)']` ou
//! un triplet), évaluées contre ce que `rustc --print cfg --target
//! <cible>` écrit.

use std::collections::BTreeSet;

/// La configuration d'une cible : noms seuls (`unix`) et paires
/// (`target_os="none"`).
#[derive(Debug, Default, Clone)]
pub struct Cfg {
    names: BTreeSet<String>,
    pairs: BTreeSet<(String, String)>,
}

impl Cfg {
    /// Lit la sortie de `rustc --print cfg`.
    #[must_use]
    pub fn parse(text: &str) -> Self {
        let mut cfg = Self::default();
        for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
            match line.split_once('=') {
                Some((k, v)) => {
                    cfg.pairs
                        .insert((k.trim().to_owned(), v.trim().trim_matches('"').to_owned()));
                }
                None => {
                    cfg.names.insert(line.to_owned());
                }
            }
        }
        cfg
    }

    /// Vrai si la condition `platform` (triplet ou `cfg(…)`) vaut pour la
    /// cible `target`. Une condition mal écrite ne vaut pas.
    #[must_use]
    pub fn matches(&self, platform: &str, target: &str) -> bool {
        match platform
            .trim()
            .strip_prefix("cfg(")
            .and_then(|r| r.strip_suffix(')'))
        {
            Some(expr) => {
                let tokens = tokenize(expr);
                let mut at = 0;
                let value = self.expr(&tokens, &mut at);
                value.filter(|_| at == tokens.len()).unwrap_or(false)
            }
            None => platform.trim() == target,
        }
    }

    fn expr(&self, t: &[Token], at: &mut usize) -> Option<bool> {
        let Token::Ident(name) = t.get(*at)? else {
            return None;
        };
        *at += 1;
        match (name.as_str(), t.get(*at)) {
            ("all" | "any" | "not", Some(Token::Open)) => {
                *at += 1;
                let mut values = Vec::new();
                while t.get(*at) != Some(&Token::Close) {
                    values.push(self.expr(t, at)?);
                    match t.get(*at)? {
                        Token::Comma => *at += 1,
                        Token::Close => {}
                        _ => return None,
                    }
                }
                *at += 1;
                match name.as_str() {
                    "all" => Some(values.iter().all(|v| *v)),
                    "any" => Some(values.iter().any(|v| *v)),
                    _ => (values.len() == 1).then(|| !values[0]),
                }
            }
            (_, Some(Token::Equals)) => {
                *at += 1;
                let Token::Str(value) = t.get(*at)? else {
                    return None;
                };
                *at += 1;
                Some(self.pairs.contains(&(name.clone(), value.clone())))
            }
            _ => Some(self.names.contains(name)),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Token {
    Ident(String),
    Str(String),
    Open,
    Close,
    Comma,
    Equals,
}

fn tokenize(s: &str) -> Vec<Token> {
    let mut out = Vec::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '(' => out.push(Token::Open),
            ')' => out.push(Token::Close),
            ',' => out.push(Token::Comma),
            '=' => out.push(Token::Equals),
            '"' => {
                let mut v = String::new();
                for c in chars.by_ref() {
                    if c == '"' {
                        break;
                    }
                    v.push(c);
                }
                out.push(Token::Str(v));
            }
            c if c.is_whitespace() => {}
            c => {
                let mut v = String::from(c);
                while let Some(&n) = chars.peek() {
                    if n.is_alphanumeric() || n == '_' {
                        v.push(n);
                        chars.next();
                    } else {
                        break;
                    }
                }
                out.push(Token::Ident(v));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conditions() {
        let cfg = Cfg::parse(
            "debug_assertions\npanic=\"abort\"\ntarget_arch=\"x86_64\"\ntarget_os=\"none\"\n",
        );
        let t = "x86_64-unknown-none";
        assert!(cfg.matches("cfg(target_arch = \"x86_64\")", t));
        assert!(!cfg.matches("cfg(unix)", t));
        assert!(cfg.matches("cfg(not(unix))", t));
        assert!(cfg.matches("cfg(all(target_os = \"none\", not(windows)))", t));
        assert!(cfg.matches("cfg(any(windows, target_arch = \"x86_64\"))", t));
        assert!(!cfg.matches("cfg(any())", t));
        assert!(cfg.matches("cfg(all())", t));
        assert!(cfg.matches("x86_64-unknown-none", t));
        assert!(!cfg.matches("x86_64-unknown-linux-gnu", t));
        assert!(!cfg.matches("cfg(target_os = )", t));
    }
}
