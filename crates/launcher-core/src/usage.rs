//! Quién está usando los archivos de cada instancia.
//!
//! Jugar, hacer o restaurar una copia y editar el contenido tocan la misma carpeta. Todos
//! reservan aquí antes de empezar, con una sola comprobación, para no pisarse.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

use crate::{Error, Result};

/// Para qué se reserva la instancia.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Use {
    /// El juego: desde que se prepara el lanzamiento hasta que se cierra.
    Play,
    /// Hacer o restaurar una copia: nadie más puede tocar los archivos.
    Backup,
    /// Cambios que no se pueden hacer con el juego abierto (mods, servidores, borrar...).
    Edit,
    /// Cambios permitidos con el juego abierto (resource packs y shaders).
    LiveEdit,
}

#[derive(Debug, Default)]
struct Slot {
    playing: bool,
    /// Una copia está leyendo o escribiendo los archivos.
    backup_files: bool,
    /// Hay una copia en marcha, aunque ya solo esté subiendo el zip.
    backup: bool,
    edits: usize,
    live_edits: usize,
}

impl Slot {
    fn check(&self, what: Use) -> Result<()> {
        let editing = self.edits > 0;
        let reason = match what {
            Use::Play if self.playing => "esta instancia ya está en marcha",
            Use::Play if self.backup_files => "espera a que termine la copia antes de jugar",
            Use::Play if editing => "espera a que terminen los cambios de la instancia",
            Use::Backup if self.playing => "cierra el juego antes de hacer o restaurar una copia",
            Use::Backup if self.backup => "ya hay una copia en marcha para esta instancia",
            Use::Backup if editing || self.live_edits > 0 => {
                "espera a que terminen los cambios de la instancia"
            }
            Use::Edit if self.playing => "cierra el juego antes de cambiar la instancia",
            Use::Edit | Use::LiveEdit if self.backup_files => {
                "espera a que termine la copia antes de cambiar la instancia"
            }
            _ => return Ok(()),
        };
        Err(Error::Other(reason.into()))
    }

    fn is_free(&self) -> bool {
        !self.playing && !self.backup && self.edits == 0 && self.live_edits == 0
    }
}

/// Reservas de todas las instancias. Clonar comparte el mismo estado.
#[derive(Debug, Clone, Default)]
pub struct InstanceUsage {
    slots: Arc<Mutex<HashMap<String, Slot>>>,
}

impl InstanceUsage {
    fn slots(&self) -> MutexGuard<'_, HashMap<String, Slot>> {
        // Los cambios son asignaciones sueltas: el estado vale aunque otro hilo fallara.
        self.slots.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Comprueba y reserva de una vez. Se libera al soltar el resultado.
    pub fn claim(&self, id: &str, what: Use) -> Result<Claim> {
        let mut slots = self.slots();
        if let Some(slot) = slots.get(id) {
            slot.check(what)?;
        }
        let slot = slots.entry(id.to_owned()).or_default();
        match what {
            Use::Play => slot.playing = true,
            Use::Backup => {
                slot.backup = true;
                slot.backup_files = true;
            }
            Use::Edit => slot.edits += 1,
            Use::LiveEdit => slot.live_edits += 1,
        }
        Ok(Claim {
            usage: self.clone(),
            id: id.to_owned(),
            what,
        })
    }
}

/// Reserva de una instancia.
#[derive(Debug)]
#[must_use = "la reserva se libera al soltarla"]
pub struct Claim {
    usage: InstanceUsage,
    id: String,
    what: Use,
}

impl Claim {
    /// La copia ya no necesita los archivos (solo queda subir el zip): se puede volver a
    /// jugar, pero no empezar otra copia.
    pub fn release_files(&self) {
        if self.what == Use::Backup
            && let Some(slot) = self.usage.slots().get_mut(&self.id)
        {
            slot.backup_files = false;
        }
    }
}

impl Drop for Claim {
    fn drop(&mut self) {
        let mut slots = self.usage.slots();
        let Some(slot) = slots.get_mut(&self.id) else {
            return;
        };
        match self.what {
            Use::Play => slot.playing = false,
            Use::Backup => {
                slot.backup = false;
                slot.backup_files = false;
            }
            Use::Edit => slot.edits -= 1,
            Use::LiveEdit => slot.live_edits -= 1,
        }
        if slot.is_free() {
            slots.remove(&self.id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Use::*;
    use super::*;

    /// ¿Se puede empezar `second` mientras dura `first`?
    fn together(first: Use, second: Use) -> bool {
        let usage = InstanceUsage::default();
        let _first = usage.claim("a", first).unwrap();
        // Otra instancia nunca se ve afectada
        assert!(usage.claim("b", second).is_ok());
        usage.claim("a", second).is_ok()
    }

    #[test]
    fn backup_excludes_everything() {
        for other in [Play, Backup, Edit, LiveEdit] {
            assert!(!together(Backup, other), "{other:?} durante una copia");
            assert!(!together(other, Backup), "copia durante {other:?}");
        }
    }

    #[test]
    fn game_only_allows_live_edits() {
        assert!(!together(Play, Play));
        assert!(!together(Play, Edit));
        assert!(!together(Edit, Play));
        assert!(together(Play, LiveEdit));
        assert!(together(LiveEdit, Play));
        assert!(together(Edit, Edit));
    }

    #[test]
    fn released_on_drop() {
        let usage = InstanceUsage::default();
        let one = usage.claim("a", Edit).unwrap();
        let two = usage.claim("a", Edit).unwrap();
        drop(one);
        assert!(usage.claim("a", Play).is_err());
        drop(two);
        drop(usage.claim("a", Play).unwrap());
        drop(usage.claim("a", Backup).unwrap());
        assert!(usage.slots().is_empty());
    }

    #[test]
    fn can_play_while_uploading() {
        let usage = InstanceUsage::default();
        let backup = usage.claim("a", Backup).unwrap();
        backup.release_files();
        assert!(usage.claim("a", Backup).is_err());
        let game = usage.claim("a", Play).unwrap();
        drop(backup);
        assert!(usage.claim("a", Play).is_err());
        drop(game);
        assert!(usage.slots().is_empty());
    }
}
