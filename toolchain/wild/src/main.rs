//! `wild` pour Silex : l'éditeur de liens [wild](https://github.com/wild-linker/wild)
//! (crate `libwild`, sans modification) avec un système de fichiers fait
//! de `std::fs`.
//!
//! Silex ne projette pas un fichier en mémoire (`mmap`) : chaque entrée
//! est lue en entier (`std::fs::read`), et la sortie est remplie en
//! mémoire puis écrite d'un coup à la fin (`std::fs::write`), comme le
//! fait `libwild` pour wasm. Les arguments sont ceux de `ld` (`rustc` les
//! donne avec `-flavor gnu`, que `wild` accepte).

use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use libwild::{FileSystem, FileType, InputFileData, Linker, OutputFileData, OutputOptions};

/// Un fichier d'entrée, lu en entier.
#[derive(Debug)]
struct Input(Vec<u8>);

impl InputFileData for Input {
    fn bytes(&self) -> &[u8] {
        &self.0
    }
}

/// La sortie, remplie en mémoire, écrite par [`OutputFileData::finish`].
struct Output {
    path: Arc<Path>,
    bytes: Vec<u8>,
}

impl OutputFileData for Output {
    fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    fn bytes_mut(&mut self) -> &mut [u8] {
        &mut self.bytes
    }

    fn finish(self) -> libwild::error::Result {
        std::fs::write(&self.path, &self.bytes).map_err(|e| {
            libwild::error!(
                "{e} ({:?}): cannot write `{}`",
                e.kind(),
                self.path.display()
            )
        })
    }
}

/// Les fichiers de Silex, par `std::fs`.
struct SilexFileSystem;

impl FileSystem for SilexFileSystem {
    type Input = Input;
    type Output = Output;

    fn open_input(
        &self,
        path: &Path,
        _prepopulate_maps: bool,
    ) -> libwild::error::Result<(Self::Input, Option<Arc<File>>)> {
        let bytes = std::fs::read(path).map_err(|e| {
            libwild::error!("{e} ({:?}): cannot read `{}`", e.kind(), path.display())
        })?;
        Ok((Input(bytes), None))
    }

    fn file_type(&self, path: &Path) -> libwild::error::Result<FileType> {
        let kind = std::fs::metadata(path)?.file_type();
        Ok(if kind.is_file() {
            FileType::File
        } else if kind.is_dir() {
            FileType::Directory
        } else {
            FileType::Other
        })
    }

    fn canonicalize(&self, path: &Path) -> libwild::error::Result<PathBuf> {
        Ok(std::fs::canonicalize(path)?)
    }

    fn remove_file(&self, path: &Path) -> libwild::error::Result<()> {
        Ok(std::fs::remove_file(path)?)
    }

    fn rename_file(&self, path: &Path, new_path: &Path) -> libwild::error::Result<()> {
        Ok(std::fs::rename(path, new_path)?)
    }

    fn create_output(
        &self,
        path: Arc<Path>,
        options: OutputOptions,
    ) -> libwild::error::Result<Self::Output> {
        let size = usize::try_from(options.size)
            .map_err(|_| libwild::error!("output too large: {} bytes", options.size))?;
        Ok(Output {
            path,
            bytes: vec![0; size],
        })
    }

    fn write_auxiliary(&self, path: &Path, bytes: &[u8]) -> libwild::error::Result {
        Ok(std::fs::write(path, bytes)?)
    }
}

fn link() -> libwild::error::Result {
    let arguments = || std::env::args();
    let mut args = libwild::Args::new(arguments)?;
    args.parse(arguments)?;
    let linker = Linker::with_file_system(SilexFileSystem);
    linker.run(&args)?;
    Ok(())
}

fn main() -> ExitCode {
    match link() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("wild: error: {e:?}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("silex-wild-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn input_is_read_whole() {
        let dir = scratch("input");
        let path = dir.join("a.o");
        std::fs::write(&path, b"\x7fELF object").unwrap();
        let (input, file) = SilexFileSystem.open_input(&path, false).unwrap();
        assert_eq!(input.bytes(), b"\x7fELF object");
        assert!(file.is_none());
        assert!(
            SilexFileSystem
                .open_input(&dir.join("absent.o"), false)
                .is_err()
        );
    }

    #[test]
    fn output_is_written_at_finish() {
        let dir = scratch("output");
        let path: Arc<Path> = dir.join("bonjour").into();
        let options = OutputOptions {
            size: 4,
            file_replacement_mode: libwild::FileReplacementMode::UnlinkAndReplace,
            write_mode: None,
        };
        let mut output = SilexFileSystem
            .create_output(path.clone(), options)
            .unwrap();
        assert_eq!(output.bytes(), &[0; 4]);
        output.bytes_mut().copy_from_slice(b"wild");
        assert!(!path.exists());
        output.finish().unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"wild");
    }

    #[test]
    fn file_types() {
        let dir = scratch("types");
        let file = dir.join("f");
        std::fs::write(&file, b"").unwrap();
        assert!(matches!(
            SilexFileSystem.file_type(&file),
            Ok(FileType::File)
        ));
        assert!(matches!(
            SilexFileSystem.file_type(&dir),
            Ok(FileType::Directory)
        ));
        assert!(SilexFileSystem.file_type(&dir.join("absent")).is_err());
    }
}
