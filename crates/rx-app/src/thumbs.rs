//! Caché de miniaturas, generadas bajo demanda en segundo plano.
//!
//! - **Bajo demanda**: solo se piden las de los archivos visibles en pantalla.
//! - **Las más recientes primero**: las peticiones van a una pila, no a una cola.
//!   Si bajas deprisa por una carpeta de 5.000 fotos, se generan primero las que
//!   estás viendo ahora, no las que pasaron hace un segundo. Si la pila crece
//!   demasiado, se descartan las más antiguas.
//! - **Memoria acotada**: guardamos como mucho `CAPACITY` texturas y, al llenarse,
//!   se libera la que lleva más tiempo sin dibujarse (LRU). Una miniatura de 96 px
//!   ocupa unos 36 KB, así que el máximo ronda los 9 MB.
//! - **Hilos**: dos, cada uno con COM inicializado (lo exige la API de Windows).

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex};

use crossbeam_channel::Sender;
use egui::{ColorImage, Context, TextureHandle, TextureOptions};

use crate::workers::Event;

/// Ruta + tamaño pedido (la misma foto a 96 px y a 320 px son dos miniaturas).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ThumbKey {
    pub path: PathBuf,
    pub size: u32,
}

enum Slot {
    Pending,
    /// El archivo no tiene miniatura: no volver a pedirla.
    None,
    Ready(TextureHandle),
}

const CAPACITY: usize = 256;
const MAX_QUEUE: usize = 512;
const THREADS: usize = 2;

struct Queue {
    stack: Mutex<Vec<ThumbKey>>,
    wake: Condvar,
}

pub struct Thumbs {
    slots: HashMap<ThumbKey, (Slot, u64)>,
    /// Contador de fotogramas, para saber qué se usó hace más tiempo.
    frame: u64,
    queue: Arc<Queue>,
}

impl Thumbs {
    pub fn new(tx: Sender<Event>, ctx: Context) -> Self {
        let queue = Arc::new(Queue { stack: Mutex::new(Vec::new()), wake: Condvar::new() });
        for i in 0..THREADS {
            let (queue, tx, ctx) = (Arc::clone(&queue), tx.clone(), ctx.clone());
            std::thread::Builder::new()
                .name(format!("thumbs-{i}"))
                .spawn(move || {
                    let _com = rx_win::ComGuard::new();
                    loop {
                        let key = {
                            let mut stack = queue.stack.lock().unwrap_or_else(|e| e.into_inner());
                            loop {
                                if let Some(k) = stack.pop() {
                                    break k;
                                }
                                stack = queue.wake.wait(stack).unwrap_or_else(|e| e.into_inner());
                            }
                        };
                        let image = rx_win::thumbnail::thumbnail(&key.path, key.size).map(|t| {
                            ColorImage::from_rgba_premultiplied([t.width as usize, t.height as usize], &t.rgba)
                        });
                        if tx.send(Event::Thumb { key, image }).is_err() {
                            return; // la app se cerró
                        }
                        ctx.request_repaint();
                    }
                })
                .expect("crear hilo de miniaturas");
        }
        Self { slots: HashMap::new(), frame: 0, queue }
    }

    /// Llamar una vez por fotograma.
    pub fn next_frame(&mut self) {
        self.frame += 1;
    }

    /// Textura de la miniatura si ya está; si no, la pide y devuelve `None`
    /// (mientras tanto se dibuja el icono normal).
    pub fn get(&mut self, path: PathBuf, size: u32) -> Option<&TextureHandle> {
        let key = ThumbKey { path, size };
        let frame = self.frame;
        if !self.slots.contains_key(&key) {
            self.slots.insert(key.clone(), (Slot::Pending, frame));
            let mut stack = self.queue.stack.lock().unwrap_or_else(|e| e.into_inner());
            stack.push(key.clone());
            if stack.len() > MAX_QUEUE {
                // Las más antiguas están al principio: ya no se ven, fuera.
                let drop_n = stack.len() - MAX_QUEUE;
                for old in stack.drain(..drop_n) {
                    self.slots.remove(&old);
                }
            }
            self.queue.wake.notify_one();
            return None;
        }
        let (slot, used) = self.slots.get_mut(&key)?;
        *used = frame;
        match slot {
            Slot::Ready(tex) => Some(tex),
            _ => None,
        }
    }

    /// Ha llegado una miniatura del hilo de fondo.
    pub fn on_ready(&mut self, ctx: &Context, key: ThumbKey, image: Option<ColorImage>) {
        let Some((slot, _)) = self.slots.get_mut(&key) else { return }; // ya no interesa
        *slot = match image {
            Some(img) => Slot::Ready(ctx.load_texture(key.path.to_string_lossy(), img, TextureOptions::LINEAR)),
            None => Slot::None,
        };
        self.evict();
    }

    /// Libera las texturas que llevan más tiempo sin usarse si pasamos del límite.
    fn evict(&mut self) {
        let ready = self.slots.values().filter(|(s, _)| matches!(s, Slot::Ready(_))).count();
        if ready <= CAPACITY {
            return;
        }
        let mut by_age: Vec<(u64, ThumbKey)> = self
            .slots
            .iter()
            .filter(|(_, (s, _))| matches!(s, Slot::Ready(_)))
            .map(|(k, (_, used))| (*used, k.clone()))
            .collect();
        by_age.sort_by_key(|(used, _)| *used);
        for (_, k) in by_age.into_iter().take(ready - CAPACITY) {
            // Soltar el TextureHandle libera la textura en la GPU.
            self.slots.remove(&k);
        }
    }

    /// Olvida lo que había de una carpeta tras cambios (una foto editada debe
    /// regenerar su miniatura).
    pub fn forget_dir(&mut self, dir: &std::path::Path) {
        self.slots.retain(|k, _| k.path.parent() != Some(dir));
    }
}
