//! Symboles de fonction d'un ELF, pour nommer une adresse.

use object::{Object, ObjectSymbol, SymbolKind};

/// Les fonctions, triées par adresse : (adresse, nom lisible).
pub struct Functions(Vec<(u64, String)>);

/// Nom lisible d'un symbole : démêlé sans l'empreinte ; le code d'un
/// `asm!` que Cranelift met à part (`…E__inline_asm_…`) est nommé d'après
/// sa fonction.
pub fn readable(name: &str) -> String {
    let (base, asm) = match name.find("__inline_asm_") {
        Some(at) => (&name[..at], true),
        None => (name, false),
    };
    let base = match rustc_demangle::try_demangle(base) {
        Ok(d) => format!("{d:#}"),
        Err(_) => base.to_string(),
    };
    if asm { format!("{base} (asm!)") } else { base }
}

impl Functions {
    pub fn of(file: &object::File) -> Functions {
        let mut all: Vec<(u64, String)> = file
            .symbols()
            .filter(|s| s.kind() == SymbolKind::Text && s.is_definition())
            .filter_map(|s| Some((s.address(), readable(s.name().ok()?))))
            .collect();
        all.sort();
        all.dedup_by_key(|(address, _)| *address);
        Functions(all)
    }

    /// Les adresses où une fonction commence.
    pub fn starts(&self) -> impl Iterator<Item = u64> + '_ {
        self.0.iter().map(|(a, _)| *a)
    }

    /// La fonction qui contient `address` et le décalage dans celle-ci.
    pub fn at(&self, address: u64) -> (String, u64) {
        match self.0.partition_point(|(a, _)| *a <= address) {
            0 => ("?".to_string(), address),
            n => {
                let (start, name) = &self.0[n - 1];
                (name.clone(), address - start)
            }
        }
    }
}
