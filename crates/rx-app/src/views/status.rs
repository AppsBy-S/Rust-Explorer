//! Barra de estado: número de elementos, selección y estado del listado.

use egui::{RichText, Ui};
use rx_core::format::{size_human, thousands};
use rx_core::nav::Location;

use super::Ui2;
use crate::state::Tab;

pub fn show(ui: &mut Ui, g: &Ui2, tab: &Tab, notice: Option<&str>) {
    let dim = g.palette.text_dim;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 14.0;
        let l = &tab.listing;
        if matches!(tab.location(), Location::Path(_)) {
            ui.label(RichText::new(format!("{} elementos", thousands(l.entries.len() as u64))).size(12.0).color(dim));
            if l.hidden > 0 {
                ui.label(RichText::new(format!("{} ocultos", thousands(l.hidden as u64))).size(12.0).color(dim));
            }
            let sel = &tab.selection.items;
            if !sel.is_empty() {
                let bytes: u64 = sel.iter().map(|&i| l.entries[i as usize].size).sum();
                let mut text = format!("{} seleccionados", thousands(sel.len() as u64));
                if bytes > 0 {
                    text.push_str(&format!("  {}", size_human(bytes)));
                }
                ui.label(RichText::new(text).size(12.0).color(dim));
            }
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if l_loading(tab) {
                ui.spinner();
                ui.label(RichText::new("Cargando…").size(12.0).color(dim));
            } else if let Some(t) = tab.listing.elapsed {
                // Útil para aprender: cuánto ha tardado de verdad el disco.
                ui.label(RichText::new(format!("Listado en {} ms", t.as_millis())).size(12.0).color(dim));
            }
            if let Some(n) = notice {
                ui.label(RichText::new(n).size(12.0).color(g.palette.accent));
            }
        });
    });
}

fn l_loading(tab: &Tab) -> bool {
    tab.listing.loading && matches!(tab.location(), Location::Path(_))
}
