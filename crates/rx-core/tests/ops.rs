//! Tests de operaciones de archivos. Todo ocurre en carpetas temporales.
//!
//! El `TestHost` sustituye a la interfaz: responde a los conflictos con una
//! elección fija y, en vez de usar la papelera real de Windows (que dejaría
//! basura en tu papelera), mueve lo "tirado" a una carpeta temporal aparte.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use rx_core::ops::{self, ConflictChoice, NameStyle, OpHost, Progress, TransferKind};
use rx_core::undo::{UndoRecord, undo};

struct TestHost {
    choice: ConflictChoice,
    conflicts: usize,
    trash_dir: PathBuf,
    trashed: Vec<PathBuf>,
    cancel_after_bytes: Option<u64>,
    last: Progress,
}

impl TestHost {
    fn new(trash_dir: &Path) -> Self {
        Self {
            choice: ConflictChoice::Skip,
            conflicts: 0,
            trash_dir: trash_dir.to_path_buf(),
            trashed: Vec::new(),
            cancel_after_bytes: None,
            last: Progress::default(),
        }
    }
}

impl OpHost for TestHost {
    fn cancelled(&self) -> bool {
        self.cancel_after_bytes.is_some_and(|limit| self.last.bytes_done >= limit)
    }
    fn progress(&mut self, p: &Progress) {
        self.last = p.clone();
    }
    fn conflict(&mut self, _c: &ops::Conflict) -> (ConflictChoice, bool) {
        self.conflicts += 1;
        (self.choice, false)
    }
    fn trash(&mut self, paths: &[PathBuf]) -> Result<(), String> {
        for p in paths {
            let dest = ops::unique_path(&self.trash_dir, &p.file_name().unwrap().to_string_lossy(), NameStyle::Numbered);
            fs::rename(p, &dest).map_err(|e| e.to_string())?;
            self.trashed.push(p.clone());
        }
        Ok(())
    }
    fn copy_file(&mut self, from: &Path, to: &Path, on_bytes: &mut dyn FnMut(u64)) -> io::Result<()> {
        // Igual que la implementación por defecto, pero actualizando `last` para
        // poder simular una cancelación a mitad de archivo.
        let limit = self.cancel_after_bytes;
        let base = self.last.bytes_done;
        ops::copy_file_chunked(from, to, &mut |n| {
            on_bytes(n);
            limit.is_none_or(|l| base + n < l)
        })
    }
}

fn setup() -> (tempfile::TempDir, PathBuf, PathBuf, PathBuf) {
    let root = tempfile::tempdir().unwrap();
    let src = root.path().join("origen");
    let dst = root.path().join("destino");
    let trash = root.path().join("papelera");
    for d in [&src, &dst, &trash] {
        fs::create_dir(d).unwrap();
    }
    (root, src, dst, trash)
}

#[test]
fn copy_files_and_folders_with_progress() {
    let (_root, src, dst, trash) = setup();
    fs::write(src.join("a.txt"), b"hola").unwrap();
    fs::create_dir(src.join("sub")).unwrap();
    fs::write(src.join("sub/b.bin"), vec![7u8; 3000]).unwrap();

    let mut host = TestHost::new(&trash);
    let out = ops::transfer(TransferKind::Copy, &[src.join("a.txt"), src.join("sub")], &dst, &mut host);

    assert!(out.errors.is_empty(), "{:?}", out.errors);
    assert_eq!(fs::read(dst.join("a.txt")).unwrap(), b"hola");
    assert_eq!(fs::read(dst.join("sub/b.bin")).unwrap().len(), 3000);
    assert!(src.join("a.txt").exists(), "copiar no toca el origen");
    assert_eq!(host.last.files_done, 2);
    assert_eq!(host.last.bytes_done, 3004);
    assert_eq!(host.last.bytes_total, 3004);
    assert_eq!(out.created.len(), 2);
}

#[test]
fn copy_preserves_modified_time() {
    let (_root, src, dst, trash) = setup();
    let f = src.join("viejo.txt");
    fs::write(&f, b"x").unwrap();
    let old = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_500_000_000);
    fs::File::options().write(true).open(&f).unwrap().set_modified(old).unwrap();

    ops::transfer(TransferKind::Copy, &[f], &dst, &mut TestHost::new(&trash));
    assert_eq!(fs::metadata(dst.join("viejo.txt")).unwrap().modified().unwrap(), old);
}

#[test]
fn move_same_volume_is_a_rename_and_records_pairs() {
    let (_root, src, dst, trash) = setup();
    fs::create_dir(src.join("carpeta")).unwrap();
    fs::write(src.join("carpeta/x.txt"), b"1").unwrap();

    let out = ops::transfer(TransferKind::Move, &[src.join("carpeta")], &dst, &mut TestHost::new(&trash));
    assert!(!src.join("carpeta").exists());
    assert!(dst.join("carpeta/x.txt").exists());
    assert_eq!(out.moved, vec![(src.join("carpeta"), dst.join("carpeta"))]);
}

#[test]
fn copy_in_same_folder_makes_a_copy_name() {
    let (_root, src, _dst, trash) = setup();
    fs::write(src.join("informe.pdf"), b"1").unwrap();
    let mut host = TestHost::new(&trash);
    ops::transfer(TransferKind::Copy, &[src.join("informe.pdf")], &src, &mut host);
    ops::transfer(TransferKind::Copy, &[src.join("informe.pdf")], &src, &mut host);
    assert!(src.join("informe - copia.pdf").exists());
    assert!(src.join("informe - copia (2).pdf").exists());
    assert_eq!(host.conflicts, 0);
}

#[test]
fn conflict_skip_keeps_destination() {
    let (_root, src, dst, trash) = setup();
    fs::write(src.join("a.txt"), b"nuevo").unwrap();
    fs::write(dst.join("a.txt"), b"viejo").unwrap();
    let mut host = TestHost::new(&trash);
    host.choice = ConflictChoice::Skip;
    let out = ops::transfer(TransferKind::Copy, &[src.join("a.txt")], &dst, &mut host);
    assert_eq!(out.skipped, 1);
    assert_eq!(fs::read(dst.join("a.txt")).unwrap(), b"viejo");
}

#[test]
fn conflict_replace_sends_old_file_to_trash() {
    let (_root, src, dst, trash) = setup();
    fs::write(src.join("a.txt"), b"nuevo").unwrap();
    fs::write(dst.join("a.txt"), b"viejo").unwrap();
    let mut host = TestHost::new(&trash);
    host.choice = ConflictChoice::Replace;
    ops::transfer(TransferKind::Copy, &[src.join("a.txt")], &dst, &mut host);
    assert_eq!(fs::read(dst.join("a.txt")).unwrap(), b"nuevo");
    // Lo reemplazado no se pierde: está en la "papelera".
    assert_eq!(fs::read(trash.join("a.txt")).unwrap(), b"viejo");
}

#[test]
fn conflict_keep_both_numbers_the_new_one() {
    let (_root, src, dst, trash) = setup();
    fs::write(src.join("a.txt"), b"nuevo").unwrap();
    fs::write(dst.join("a.txt"), b"viejo").unwrap();
    let mut host = TestHost::new(&trash);
    host.choice = ConflictChoice::KeepBoth;
    ops::transfer(TransferKind::Copy, &[src.join("a.txt")], &dst, &mut host);
    assert_eq!(fs::read(dst.join("a.txt")).unwrap(), b"viejo");
    assert_eq!(fs::read(dst.join("a (2).txt")).unwrap(), b"nuevo");
}

#[test]
fn folders_merge_and_ask_per_file() {
    let (_root, src, dst, trash) = setup();
    fs::create_dir_all(src.join("f")).unwrap();
    fs::create_dir_all(dst.join("f")).unwrap();
    fs::write(src.join("f/uno.txt"), b"1").unwrap();
    fs::write(src.join("f/dos.txt"), b"2").unwrap();
    fs::write(dst.join("f/dos.txt"), b"viejo").unwrap();
    let mut host = TestHost::new(&trash);
    ops::transfer(TransferKind::Copy, &[src.join("f")], &dst, &mut host);
    assert_eq!(host.conflicts, 1, "solo dos.txt choca");
    assert!(dst.join("f/uno.txt").exists());
}

#[test]
fn cannot_copy_folder_into_itself() {
    let (_root, src, _dst, trash) = setup();
    fs::create_dir(src.join("f")).unwrap();
    let out = ops::transfer(TransferKind::Copy, std::slice::from_ref(&src), &src.join("f"), &mut TestHost::new(&trash));
    assert_eq!(out.errors.len(), 1);
}

#[test]
fn cancel_mid_file_leaves_no_partial_copy() {
    let (_root, src, dst, trash) = setup();
    fs::write(src.join("grande.bin"), vec![1u8; 3 * 1024 * 1024]).unwrap();
    let mut host = TestHost::new(&trash);
    host.cancel_after_bytes = Some(1024 * 1024);
    let out = ops::transfer(TransferKind::Copy, &[src.join("grande.bin")], &dst, &mut host);
    assert!(out.cancelled);
    assert!(!dst.join("grande.bin").exists(), "no debe quedar un archivo a medias");
    assert!(src.join("grande.bin").exists());
}

#[test]
fn rename_validates_and_never_overwrites() {
    let (_root, src, _dst, _trash) = setup();
    let a = src.join("a.txt");
    fs::write(&a, b"").unwrap();
    fs::write(src.join("b.txt"), b"").unwrap();
    assert!(ops::rename(&a, "b.txt").is_err(), "no sobrescribe");
    assert!(ops::rename(&a, "mal:nombre").is_err());
    assert!(ops::rename(&a, "CON.txt").is_err());
    let renamed = ops::rename(&a, "A.TXT").unwrap(); // solo mayúsculas: permitido
    assert!(renamed.exists());
}

#[test]
fn create_folder_picks_free_name() {
    let (_root, src, _dst, _trash) = setup();
    let a = ops::create_folder(&src, "Nueva carpeta").unwrap();
    let b = ops::create_folder(&src, "Nueva carpeta").unwrap();
    assert_eq!(a.file_name().unwrap(), "Nueva carpeta");
    assert_eq!(b.file_name().unwrap(), "Nueva carpeta (2)");
}

#[test]
fn delete_permanently_removes_files_and_trees() {
    let (_root, src, _dst, trash) = setup();
    fs::create_dir_all(src.join("t/u")).unwrap();
    fs::write(src.join("t/u/x"), b"").unwrap();
    fs::write(src.join("y"), b"").unwrap();
    let out = ops::delete_permanently(&[src.join("t"), src.join("y")], &mut TestHost::new(&trash));
    assert!(out.errors.is_empty());
    assert!(!src.join("t").exists() && !src.join("y").exists());
}

#[test]
fn undo_rename_move_and_create() {
    let (_root, src, dst, trash) = setup();
    let mut host = TestHost::new(&trash);

    // Renombrar y deshacer
    fs::write(src.join("a.txt"), b"").unwrap();
    let to = ops::rename(&src.join("a.txt"), "b.txt").unwrap();
    undo(&UndoRecord::Rename { from: src.join("a.txt"), to }, &mut host).unwrap();
    assert!(src.join("a.txt").exists() && !src.join("b.txt").exists());

    // Mover y deshacer
    let out = ops::transfer(TransferKind::Move, &[src.join("a.txt")], &dst, &mut host);
    undo(&UndoRecord::Move { pairs: out.moved }, &mut host).unwrap();
    assert!(src.join("a.txt").exists() && !dst.join("a.txt").exists());

    // Crear carpeta y deshacer: va a la papelera
    let f = ops::create_folder(&dst, "Nueva carpeta").unwrap();
    undo(&UndoRecord::CreateFolder { path: f.clone() }, &mut host).unwrap();
    assert!(!f.exists());
    assert_eq!(host.trashed, vec![f]);
}

#[test]
fn undo_refuses_when_state_changed() {
    let (_root, src, _dst, trash) = setup();
    fs::write(src.join("a.txt"), b"").unwrap();
    let to = ops::rename(&src.join("a.txt"), "b.txt").unwrap();
    // Alguien crea otro "a.txt" mientras tanto: deshacer no debe pisarlo.
    fs::write(src.join("a.txt"), b"otro").unwrap();
    let err = undo(&UndoRecord::Rename { from: src.join("a.txt"), to }, &mut TestHost::new(&trash));
    assert!(err.is_err());
    assert_eq!(fs::read(src.join("a.txt")).unwrap(), b"otro");
}

#[test]
fn name_validation() {
    assert!(ops::validate_name("informe final.pdf").is_ok());
    for bad in ["", "  ", "a/b", "a?", "fin.", "fin ", "NUL", "com1.txt", "LPT9"] {
        assert!(ops::validate_name(bad).is_err(), "{bad:?} debería ser inválido");
    }
    assert!(ops::validate_name("COM0").is_ok());
    assert!(ops::validate_name("console.txt").is_ok());
}
