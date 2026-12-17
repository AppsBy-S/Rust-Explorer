//! Tests de integración del listado. Todos trabajan en carpetas temporales creadas
//! con `tempfile`, que se borran solas al terminar: nunca tocan carpetas reales.

use std::fs;
use std::sync::atomic::{AtomicUsize, Ordering};

use rx_core::sort::{merge_new, sort_indices};
use rx_core::{FileKind, ListOptions, SortKey, SortSpec, list_dir, list_dir_all};

#[test]
fn lists_files_and_folders_with_sizes() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("hola.txt"), b"12345").unwrap();
    fs::create_dir(dir.path().join("sub")).unwrap();

    let (mut entries, summary) = list_dir_all(dir.path(), &ListOptions::default()).unwrap();
    entries.sort_by(|a, b| a.name.cmp(&b.name));

    assert_eq!(summary.total, 2);
    assert_eq!(&*entries[0].name, "hola.txt");
    assert_eq!(entries[0].size, 5);
    assert_eq!(entries[0].kind, FileKind::Text);
    assert!(entries[0].modified > 0, "la fecha debe venir rellena");
    assert!(entries[1].is_dir());
    assert_eq!(entries[1].kind, FileKind::Folder);
}

#[test]
fn missing_folder_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("no-existe");
    assert!(list_dir_all(&missing, &ListOptions::default()).is_err());
}

#[test]
fn streams_in_batches() {
    let dir = tempfile::tempdir().unwrap();
    for i in 0..1000 {
        fs::write(dir.path().join(format!("f{i}.bin")), b"").unwrap();
    }
    let opts = ListOptions { first_batch: 10, batch: 300, ..Default::default() };
    let mut sizes = Vec::new();
    let summary = list_dir(dir.path(), &opts, &|| false, |b| sizes.push(b.len())).unwrap();

    assert_eq!(summary.total, 1000);
    assert_eq!(sizes[0], 10, "el primer lote es pequeño para pintar antes");
    assert_eq!(sizes.iter().sum::<usize>(), 1000);
    assert!(sizes[1..sizes.len() - 1].iter().all(|&s| s == 300));
}

#[test]
fn cancellation_stops_early() {
    let dir = tempfile::tempdir().unwrap();
    for i in 0..500 {
        fs::write(dir.path().join(format!("f{i}")), b"").unwrap();
    }
    let seen = AtomicUsize::new(0);
    let opts = ListOptions { first_batch: 50, batch: 50, ..Default::default() };
    let summary = list_dir(
        dir.path(),
        &opts,
        &|| seen.load(Ordering::Relaxed) >= 100,
        |b| {
            seen.fetch_add(b.len(), Ordering::Relaxed);
        },
    )
    .unwrap();
    assert!(summary.cancelled);
    assert_eq!(seen.load(Ordering::Relaxed), 100);
}

#[cfg(windows)]
#[test]
fn hidden_files_are_skipped_by_default() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("visible.txt"), b"").unwrap();
    // 0x2 = FILE_ATTRIBUTE_HIDDEN: lo creamos ya oculto, sin llamadas FFI.
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .attributes(0x2)
        .open(dir.path().join("oculto.txt"))
        .unwrap();

    let (entries, summary) = list_dir_all(dir.path(), &ListOptions::default()).unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(summary.hidden_skipped, 1);

    let opts = ListOptions { show_hidden: true, ..Default::default() };
    let (entries, _) = list_dir_all(dir.path(), &opts).unwrap();
    assert_eq!(entries.len(), 2);
}

/// Listado real + ordenación incremental por lotes = ordenación completa.
#[test]
fn streamed_merge_equals_full_sort_on_real_folder() {
    let dir = tempfile::tempdir().unwrap();
    for i in 0..300 {
        fs::write(dir.path().join(format!("doc{i}.txt")), vec![0u8; i % 7]).unwrap();
    }
    fs::create_dir(dir.path().join("zcarpeta")).unwrap();

    let spec = SortSpec { key: SortKey::Size, descending: true };
    let opts = ListOptions { first_batch: 16, batch: 64, ..Default::default() };
    let mut entries = Vec::new();
    let mut order = Vec::new();
    list_dir(dir.path(), &opts, &|| false, |batch| {
        let from = entries.len();
        entries.extend(batch);
        merge_new(&entries, &mut order, from, spec);
    })
    .unwrap();

    let mut full: Vec<u32> = (0..entries.len() as u32).collect();
    sort_indices(&entries, &mut full, spec);
    assert_eq!(order, full);
    assert!(entries[order[0] as usize].is_dir(), "carpetas primero");
}
