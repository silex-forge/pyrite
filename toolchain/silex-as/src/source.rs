//! Le texte source : commentaires (`#` jusqu'à la fin de la ligne,
//! `/* … */`), instructions séparées par une fin de ligne ou `;`, puis les
//! macros de GNU as (`.macro`/`.endm`, `.irp`, `.irpc`, `.rept`/`.endr`)
//! et l'assemblage conditionnel (`.if`, `.ifdef`, `.ifndef`, `.else`,
//! `.elseif`, `.endif`), déroulés avant l'assemblage proprement dit.

use std::collections::HashMap;

/// Une instruction du texte, avec sa ligne d'origine (pour les messages).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Statement {
    pub line: usize,
    pub text: String,
}

/// Découpe le texte en instructions : commentaires retirés, `;` et fins
/// de ligne comme séparateurs (sauf dans une chaîne), espaces de bord ôtés,
/// lignes vides sautées.
pub fn split(text: &str) -> Vec<Statement> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut line = 1;
    let mut start_line = 1;
    let mut chars = text.chars().peekable();
    let mut in_string = false;
    let push = |current: &mut String, out: &mut Vec<Statement>, line: usize| {
        let t = current.trim();
        if !t.is_empty() {
            out.push(Statement {
                line,
                text: t.to_string(),
            });
        }
        current.clear();
    };
    while let Some(c) = chars.next() {
        if in_string {
            current.push(c);
            if c == '\\' {
                if let Some(n) = chars.next() {
                    current.push(n);
                }
            } else if c == '"' {
                in_string = false;
            } else if c == '\n' {
                line += 1;
            }
            continue;
        }
        match c {
            '"' => {
                if current.trim().is_empty() {
                    start_line = line;
                }
                in_string = true;
                current.push(c);
            }
            '#' => {
                // Jusqu'à la fin de la ligne.
                for n in chars.by_ref() {
                    if n == '\n' {
                        push(&mut current, &mut out, start_line);
                        line += 1;
                        start_line = line;
                        break;
                    }
                }
            }
            '/' if chars.peek() == Some(&'*') => {
                chars.next();
                let mut prev = ' ';
                for n in chars.by_ref() {
                    if n == '\n' {
                        line += 1;
                    }
                    if prev == '*' && n == '/' {
                        break;
                    }
                    prev = n;
                }
                current.push(' ');
            }
            ';' => {
                push(&mut current, &mut out, start_line);
                start_line = line;
            }
            '\n' => {
                push(&mut current, &mut out, start_line);
                line += 1;
                start_line = line;
            }
            _ => {
                if current.trim().is_empty() && !c.is_whitespace() {
                    start_line = line;
                }
                current.push(c);
            }
        }
    }
    push(&mut current, &mut out, start_line);
    out
}

/// Ce que le dérouleur demande à l'assembleur.
pub trait Sink {
    /// Une instruction ou une directive à assembler, dans l'ordre.
    fn statement(&mut self, s: &Statement) -> Result<(), String>;
    /// La valeur constante d'une expression (`.if`, `.rept`), avec ce qui
    /// est défini jusqu'ici.
    fn constant(&mut self, expr: &str) -> Result<i64, String>;
    /// Vrai si le symbole est défini jusqu'ici (`.ifdef`).
    fn defined(&self, name: &str) -> bool;
}

#[derive(Clone, Debug)]
struct Macro {
    params: Vec<Param>,
    body: Vec<Statement>,
}

#[derive(Clone, Debug)]
struct Param {
    name: String,
    default: Option<String>,
    vararg: bool,
}

/// État d'un `.if` : `taken` si une branche a déjà été prise, `active` si
/// la branche courante s'assemble.
struct Cond {
    taken: bool,
    active: bool,
    parent_active: bool,
}

/// Profondeur maximale d'appels de macros (une macro qui s'appelle sans
/// fin est refusée).
const MAX_DEPTH: usize = 100;

/// Le dérouleur : macros connues et compteur `\@`.
#[derive(Default)]
pub struct Expander {
    macros: HashMap<String, Macro>,
    counter: usize,
}

/// Le premier mot d'une instruction (en minuscules) et le reste.
pub fn head(text: &str) -> (String, &str) {
    let end = text.find(|c: char| c.is_whitespace()).unwrap_or(text.len());
    (text[..end].to_ascii_lowercase(), text[end..].trim())
}

/// Les arguments séparés par des virgules (hors parenthèses, crochets et
/// chaînes).
pub fn split_args(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut current = String::new();
    let mut in_string = false;
    let mut prev = ' ';
    for c in text.chars() {
        if in_string {
            current.push(c);
            if c == '"' && prev != '\\' {
                in_string = false;
            }
            prev = c;
            continue;
        }
        match c {
            '"' => {
                in_string = true;
                current.push(c);
            }
            '(' | '[' => {
                depth += 1;
                current.push(c);
            }
            ')' | ']' => {
                depth -= 1;
                current.push(c);
            }
            ',' if depth == 0 => {
                out.push(current.trim().to_string());
                current.clear();
            }
            _ => current.push(c),
        }
        prev = c;
    }
    if !current.trim().is_empty() || !out.is_empty() {
        out.push(current.trim().to_string());
    }
    out
}

impl Expander {
    /// Déroule `statements` et passe chaque instruction à `sink`.
    pub fn run(&mut self, statements: &[Statement], sink: &mut dyn Sink) -> Result<(), String> {
        self.block(statements, sink, 0)
    }

    fn block(
        &mut self,
        statements: &[Statement],
        sink: &mut dyn Sink,
        depth: usize,
    ) -> Result<(), String> {
        if depth > MAX_DEPTH {
            return Err("macros imbriquées trop profondément".into());
        }
        let mut conds: Vec<Cond> = Vec::new();
        let mut i = 0;
        while i < statements.len() {
            let s = &statements[i];
            let at = |e: String| format!("ligne {} : {e}", s.line);
            let (word, rest) = head(&s.text);
            let active = conds.last().is_none_or(|c| c.active);
            match word.as_str() {
                ".if" | ".ifeq" | ".ifne" | ".ifdef" | ".ifndef" | ".ifnotdef" => {
                    let truth = if active {
                        match word.as_str() {
                            ".if" | ".ifne" => sink.constant(rest).map_err(at)? != 0,
                            ".ifeq" => sink.constant(rest).map_err(at)? == 0,
                            ".ifdef" => sink.defined(rest),
                            _ => !sink.defined(rest),
                        }
                    } else {
                        false
                    };
                    conds.push(Cond {
                        taken: truth,
                        active: truth,
                        parent_active: active,
                    });
                }
                ".elseif" => {
                    let c = conds
                        .last_mut()
                        .ok_or_else(|| at("`.elseif` sans `.if`".into()))?;
                    if c.parent_active && !c.taken {
                        let truth = sink.constant(rest).map_err(at)? != 0;
                        c.active = truth;
                        c.taken = truth;
                    } else {
                        c.active = false;
                    }
                }
                ".else" => {
                    let c = conds
                        .last_mut()
                        .ok_or_else(|| at("`.else` sans `.if`".into()))?;
                    c.active = c.parent_active && !c.taken;
                    c.taken = true;
                }
                ".endif" => {
                    conds
                        .pop()
                        .ok_or_else(|| at("`.endif` sans `.if`".into()))?;
                }
                _ if !active => {
                    // Une définition ignorée se saute en entier.
                    if matches!(word.as_str(), ".macro" | ".irp" | ".irpc" | ".rept") {
                        i = block_end(statements, i)?;
                    }
                }
                ".macro" => {
                    let end = block_end(statements, i)?;
                    let (name, params) = macro_head(rest).map_err(at)?;
                    self.macros.insert(
                        name,
                        Macro {
                            params,
                            body: statements[i + 1..end].to_vec(),
                        },
                    );
                    i = end;
                }
                ".endm" | ".endr" => return Err(at(format!("`{word}` sans début"))),
                ".purgem" => {
                    self.macros.remove(rest);
                }
                ".rept" => {
                    let end = block_end(statements, i)?;
                    let n = sink.constant(rest).map_err(at)?;
                    let body = &statements[i + 1..end];
                    for _ in 0..n.max(0) {
                        self.block(body, sink, depth + 1)?;
                    }
                    i = end;
                }
                ".irp" | ".irpc" => {
                    let end = block_end(statements, i)?;
                    let mut args = split_args(rest);
                    if args.is_empty() {
                        return Err(at(format!("`{word}` sans symbole")));
                    }
                    let param = args.remove(0);
                    let values: Vec<String> = if word == ".irp" {
                        if args.is_empty() {
                            vec![String::new()]
                        } else {
                            args
                        }
                    } else {
                        args.concat().chars().map(String::from).collect()
                    };
                    let body = &statements[i + 1..end];
                    for v in values {
                        let subst = [(param.clone(), v)];
                        let expanded = substitute(body, &subst, None);
                        self.block(&expanded, sink, depth + 1)?;
                    }
                    i = end;
                }
                _ => {
                    if let Some(m) = self.macros.get(&word).cloned() {
                        let args = bind(&m.params, rest).map_err(at)?;
                        self.counter += 1;
                        let expanded = substitute(&m.body, &args, Some(self.counter - 1));
                        self.block(&expanded, sink, depth + 1)?;
                    } else {
                        sink.statement(s)?;
                    }
                }
            }
            i += 1;
        }
        if !conds.is_empty() {
            return Err("`.if` sans `.endif`".into());
        }
        Ok(())
    }
}

/// L'indice du `.endm` ou `.endr` qui ferme le bloc ouvert en `start`.
fn block_end(statements: &[Statement], start: usize) -> Result<usize, String> {
    let mut depth = 0;
    for (i, s) in statements.iter().enumerate().skip(start) {
        let (word, _) = head(&s.text);
        match word.as_str() {
            ".macro" | ".rept" | ".irp" | ".irpc" => depth += 1,
            ".endm" | ".endr" => {
                depth -= 1;
                if depth == 0 {
                    return Ok(i);
                }
            }
            _ => {}
        }
    }
    Err(format!("ligne {} : bloc non fermé", statements[start].line))
}

/// `name param, param=défaut, param:req, param:vararg`.
fn macro_head(rest: &str) -> Result<(String, Vec<Param>), String> {
    let (name, params) = match rest.find(|c: char| c.is_whitespace() || c == ',') {
        Some(n) => (&rest[..n], rest[n..].trim_start_matches(',').trim()),
        None => (rest, ""),
    };
    if name.is_empty() {
        return Err("`.macro` sans nom".into());
    }
    let list: Vec<String> = if params.contains(',') {
        split_args(params)
    } else {
        params.split_whitespace().map(String::from).collect()
    };
    let mut out = Vec::new();
    for p in list.into_iter().filter(|p| !p.is_empty()) {
        let (p, default) = match p.split_once('=') {
            Some((n, d)) => (n.trim().to_string(), Some(d.trim().to_string())),
            None => (p, None),
        };
        let (name, vararg) = match p.split_once(':') {
            Some((n, "vararg")) => (n.to_string(), true),
            Some((n, "req")) => (n.to_string(), false),
            Some((_, q)) => return Err(format!("qualificatif de paramètre `{q}` inconnu")),
            None => (p, false),
        };
        out.push(Param {
            name,
            default,
            vararg,
        });
    }
    Ok((name.to_ascii_lowercase(), out))
}

/// Les valeurs des paramètres d'un appel de macro.
fn bind(params: &[Param], rest: &str) -> Result<Vec<(String, String)>, String> {
    let args = if rest.contains(',') || params.len() <= 1 {
        if params.last().is_some_and(|p| p.vararg) {
            // Le dernier paramètre prend tout le reste.
            let all = split_args(rest);
            let n = params.len().saturating_sub(1);
            let mut v: Vec<String> = all.iter().take(n).cloned().collect();
            v.push(all.iter().skip(n).cloned().collect::<Vec<_>>().join(", "));
            v
        } else if params.len() <= 1 {
            vec![rest.to_string()]
        } else {
            split_args(rest)
        }
    } else {
        rest.split_whitespace().map(String::from).collect()
    };
    if args.len() > params.len() && !(params.is_empty() && args.iter().all(String::is_empty)) {
        return Err(format!(
            "{} arguments pour {} paramètres",
            args.len(),
            params.len()
        ));
    }
    params
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let v = args
                .get(i)
                .filter(|a| !a.is_empty())
                .cloned()
                .or_else(|| p.default.clone());
            Ok((p.name.clone(), v.unwrap_or_default()))
        })
        .collect()
}

/// Remplace `\param` par sa valeur, `\()` par rien et `\@` par le numéro
/// d'appel.
fn substitute(
    body: &[Statement],
    args: &[(String, String)],
    counter: Option<usize>,
) -> Vec<Statement> {
    body.iter()
        .map(|s| {
            let mut out = String::new();
            let mut rest = s.text.as_str();
            while let Some(pos) = rest.find('\\') {
                out.push_str(&rest[..pos]);
                rest = &rest[pos + 1..];
                if let Some(r) = rest.strip_prefix("()") {
                    rest = r;
                    continue;
                }
                if let (Some(r), Some(n)) = (rest.strip_prefix('@'), counter) {
                    out.push_str(&n.to_string());
                    rest = r;
                    continue;
                }
                let name_len = rest
                    .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                    .unwrap_or(rest.len());
                match args.iter().find(|(n, _)| *n == rest[..name_len]) {
                    Some((_, v)) => {
                        out.push_str(v);
                        rest = &rest[name_len..];
                    }
                    None => out.push('\\'),
                }
            }
            out.push_str(rest);
            Statement {
                line: s.line,
                text: out,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Collect {
        out: Vec<String>,
        consts: HashMap<String, i64>,
    }

    impl Sink for Collect {
        fn statement(&mut self, s: &Statement) -> Result<(), String> {
            if let Some(rest) = s.text.strip_prefix(".set ") {
                let (n, v) = rest.split_once(',').unwrap();
                self.consts
                    .insert(n.trim().into(), v.trim().parse().unwrap());
            }
            self.out.push(s.text.clone());
            Ok(())
        }
        fn constant(&mut self, expr: &str) -> Result<i64, String> {
            expr.trim().parse().or_else(|_| {
                self.consts
                    .get(expr.trim())
                    .copied()
                    .ok_or("inconnu".into())
            })
        }
        fn defined(&self, name: &str) -> bool {
            self.consts.contains_key(name)
        }
    }

    fn expand(text: &str) -> Vec<String> {
        let mut c = Collect::default();
        Expander::default().run(&split(text), &mut c).unwrap();
        c.out
    }

    #[test]
    fn commentaires_et_separateurs() {
        let s = split("mov rax, 1 # un\n/* deux\n trois */ nop; ret\n.ascii \"a;#b\"\n");
        let texts: Vec<_> = s.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(texts, ["mov rax, 1", "nop", "ret", ".ascii \"a;#b\""]);
        assert_eq!(s[1].line, 3);
        assert_eq!(s[3].line, 4);
    }

    #[test]
    fn macros_et_repetitions() {
        let text = ".macro m a, b=2\nmov \\a, \\b\n.endm\nm rax\nm rbx, 3\n\
                    .irp r, rcx, rdx\npush \\r\n.endr\n.rept 2\nnop\n.endr\n\
                    .macro n\nlabel\\@:\n.endm\nn\nn";
        assert_eq!(
            expand(text),
            [
                "mov rax, 2",
                "mov rbx, 3",
                "push rcx",
                "push rdx",
                "nop",
                "nop",
                "label2:",
                "label3:"
            ]
        );
    }

    #[test]
    fn conditions() {
        let text = ".set x, 1\n.if x\na\n.else\nb\n.endif\n.if 0\nc\n.elseif 1\nd\n.else\ne\n.endif\n\
                    .ifdef y\nf\n.endif\n.ifndef y\ng\n.endif\n.if 0\n.macro z\n.endm\n.endif";
        assert_eq!(expand(text), [".set x, 1", "a", "d", "g"]);
    }

    #[test]
    fn erreurs() {
        let mut c = Collect::default();
        assert!(
            Expander::default()
                .run(&split(".if 1\nnop"), &mut c)
                .is_err()
        );
        assert!(Expander::default().run(&split(".endif"), &mut c).is_err());
        assert!(
            Expander::default()
                .run(&split(".macro m\nnop"), &mut c)
                .is_err()
        );
        assert!(
            Expander::default()
                .run(&split(".macro m\nm\n.endm\nm"), &mut c)
                .is_err()
        );
    }
}
