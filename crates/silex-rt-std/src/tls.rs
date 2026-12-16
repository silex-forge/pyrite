//! Bloc des variables locales d'un fil (`thread_local!`, `#[thread_local]`)
//! — logique pure, essayée sur l'hôte et sous Miri, et comparée à celle du
//! chargeur de Basalte (`basalte-elf`), qui pose le bloc du fil initial.
//!
//! Variante II d'x86-64 : les variables sont juste sous le pointeur de fil
//! (`FS`), à `tp - offset` ; au pointeur, un bloc de contrôle de
//! [`TCB_SIZE`] octets : `fs:0` le pointeur lui-même, `fs:8` et `fs:16`
//! l'adresse et la taille de `.eh_frame_hdr`, `fs:24` zéro. Le code
//! compilé lit une variable à `fs:[x@tpoff]` : l'écart doit être celui
//! que l'éditeur de liens a calculé, d'où la règle d'alignement de musl
//! (`tp - offset ≡ vaddr` modulo l'alignement), la même que Basalte.

/// Taille du bloc de contrôle au pointeur de fil.
pub const TCB_SIZE: u64 = 32;
/// Alignement minimal du pointeur de fil.
const TP_ALIGN: u64 = 16;
/// Plus grand alignement accepté (celui de Basalte).
pub const MAX_ALIGN: u64 = 4096;
/// Plus grand segment accepté (celui de Basalte).
pub const MAX_SIZE: u64 = 1 << 20;

/// En-tête de programme `PT_TLS`.
const PT_TLS: u32 = 7;
/// Octets d'un en-tête de programme ELF64.
pub const PHDR_BYTES: usize = 56;

/// Le modèle des variables locales : le segment `PT_TLS` de l'exécutable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Template {
    /// Adresse de `.tdata` relative à la base de l'image.
    pub vaddr: u64,
    /// Octets de `.tdata` ; le reste jusqu'à `mem_size`, `.tbss`, à zéro.
    pub file_size: u64,
    /// Octets des variables.
    pub mem_size: u64,
    /// Puissance de deux, de 1 à [`MAX_ALIGN`].
    pub align: u64,
}

fn word(bytes: &[u8], at: usize) -> Option<u64> {
    let raw = bytes.get(at..at.checked_add(8)?)?;
    Some(u64::from_le_bytes(raw.try_into().ok()?))
}

impl Template {
    /// Le modèle du segment `PT_TLS` parmi les en-têtes de programme
    /// `phdrs` (ELF64, petit-boutiste), s'il y en a un et qu'il est sain
    /// (mêmes règles que Basalte) ; `None` sinon.
    #[must_use]
    pub fn from_program_headers(phdrs: &[u8]) -> Option<Self> {
        let header = phdrs.chunks_exact(PHDR_BYTES).find(|h| {
            h.get(..4)
                .and_then(|t| t.try_into().ok())
                .map(u32::from_le_bytes)
                == Some(PT_TLS)
        })?;
        let align = word(header, 48)?.max(1);
        let template = Self {
            vaddr: word(header, 16)?,
            file_size: word(header, 32)?,
            mem_size: word(header, 40)?,
            align,
        };
        let sound = align.is_power_of_two()
            && align <= MAX_ALIGN
            && template.file_size <= template.mem_size
            && template.mem_size <= MAX_SIZE
            && template.vaddr.checked_add(template.mem_size).is_some();
        sound.then_some(template)
    }

    /// Distance du début des variables au pointeur de fil.
    #[must_use]
    pub const fn offset(&self) -> u64 {
        let pad = 0u64.wrapping_sub(self.mem_size).wrapping_sub(self.vaddr)
            & (self.align.wrapping_sub(1));
        self.mem_size.saturating_add(pad)
    }

    /// Position du pointeur de fil dans un bloc aligné sur une page.
    #[must_use]
    pub const fn thread_pointer(&self) -> u64 {
        let align = if self.align > TP_ALIGN {
            self.align
        } else {
            TP_ALIGN
        };
        self.offset().next_multiple_of(align)
    }

    /// Taille du bloc d'un fil : variables, puis bloc de contrôle.
    #[must_use]
    pub const fn block_size(&self) -> u64 {
        self.thread_pointer().saturating_add(TCB_SIZE)
    }

    /// Écrit le bloc d'un fil dans `block`, qui sera à `block_va` (aligné
    /// sur une page) : `tdata` (`.tdata` de l'image chargée, donc déjà
    /// relogée), `.tbss` à zéro, bloc de contrôle avec `eh_frame` (adresse
    /// et taille de `.eh_frame_hdr`). Rend le pointeur de fil ; `None` si
    /// `block` est trop court ou `tdata` n'a pas `file_size` octets (rien
    /// d'écrit alors).
    pub fn write_block(
        &self,
        block: &mut [u8],
        block_va: u64,
        tdata: &[u8],
        eh_frame: (u64, u64),
    ) -> Option<u64> {
        let size = usize::try_from(self.block_size()).ok()?;
        if u64::try_from(tdata.len()).ok()? != self.file_size {
            return None;
        }
        let block = block.get_mut(..size)?;
        let tp_at = usize::try_from(self.thread_pointer()).ok()?;
        let start = tp_at.checked_sub(usize::try_from(self.offset()).ok()?)?;
        block.fill(0);
        block
            .get_mut(start..start.checked_add(tdata.len())?)?
            .copy_from_slice(tdata);
        let tp = block_va.checked_add(self.thread_pointer())?;
        let tcb = block.get_mut(tp_at..)?;
        for (slot, value) in tcb.chunks_exact_mut(8).zip([tp, eh_frame.0, eh_frame.1, 0]) {
            slot.copy_from_slice(&value.to_le_bytes());
        }
        Some(tp)
    }
}

#[cfg(test)]
mod tests;
