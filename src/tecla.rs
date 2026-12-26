//! Qué quiere decir cada pulsación de la tecla de dictar. Sin Windows, para poder probarlo.

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Accion {
    Empezar,
    Terminar,
    Cancelar,
}

#[derive(Debug, PartialEq, Clone, Copy)]
enum Estado {
    Libre,
    /// Dictando mientras se mantiene.
    Mantenida(u64),
    /// Un toque corto: puede venir el segundo.
    Toque(u64),
    /// Dictado de manos libres; `bool`: aún no ha soltado el segundo toque.
    Manos(u64, bool),
    /// Ya acabó, falta que suelte.
    Soltar,
}

const CORTO: u64 = 250;
const ESPERA: u64 = 350;
const MAXIMO: u64 = 10 * 60_000;

pub struct Tecla(Estado);

impl Default for Tecla {
    fn default() -> Self {
        Tecla(Estado::Libre)
    }
}

impl Tecla {
    pub fn manos_libres(&self) -> bool {
        matches!(self.0, Estado::Manos(..))
    }

    pub fn dictando(&self) -> bool {
        !matches!(self.0, Estado::Libre | Estado::Soltar)
    }

    /// `otra`: hay otra tecla pulsada, así que es un atajo y no un dictado.
    pub fn mirar(&mut self, ahora: u64, abajo: bool, otra: bool, escape: bool) -> Option<Accion> {
        use Estado::*;
        let (nuevo, accion) = match self.0 {
            Libre if abajo && otra => (Soltar, None),
            Libre if abajo => (Mantenida(ahora), Some(Accion::Empezar)),
            Libre => (Libre, None),
            Mantenida(_) | Toque(_) | Manos(..) if escape => (Soltar, Some(Accion::Cancelar)),
            Mantenida(_) if abajo && otra => (Soltar, Some(Accion::Cancelar)),
            Mantenida(d) if ahora - d > MAXIMO => (Soltar, Some(Accion::Terminar)),
            Mantenida(d) if abajo => (Mantenida(d), None),
            Mantenida(d) if ahora - d < CORTO => (Toque(ahora), None),
            Mantenida(_) => (Libre, Some(Accion::Terminar)),
            Toque(_) if abajo => (Manos(ahora, true), None),
            Toque(d) if ahora - d > ESPERA => (Libre, Some(Accion::Cancelar)),
            Toque(d) => (Toque(d), None),
            Manos(d, false) if abajo || ahora - d > MAXIMO => (Soltar, Some(Accion::Terminar)),
            Manos(d, pulsada) => (Manos(d, pulsada && abajo), None),
            Soltar if abajo => (Soltar, None),
            Soltar => (Libre, None),
        };
        self.0 = nuevo;
        accion
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use Accion::*;

    fn correr(pasos: &[(u64, bool, bool, bool)]) -> Vec<Accion> {
        let mut t = Tecla::default();
        pasos.iter().filter_map(|p| t.mirar(p.0, p.1, p.2, p.3)).collect()
    }

    #[test]
    fn mantener() {
        assert_eq!(correr(&[(0, true, false, false), (900, true, false, false), (1000, false, false, false)]), [Empezar, Terminar]);
    }

    #[test]
    fn atajo_no_dicta() {
        assert_eq!(correr(&[(0, true, false, false), (100, true, true, false), (900, true, false, false), (1000, false, false, false)]), [Empezar, Cancelar]);
        assert_eq!(correr(&[(0, true, true, false), (900, true, false, false)]), []);
    }

    #[test]
    fn un_toque_no_escribe() {
        assert_eq!(correr(&[(0, true, false, false), (100, false, false, false), (600, false, false, false)]), [Empezar, Cancelar]);
    }

    #[test]
    fn manos_libres() {
        let ida = [(0, true, false, false), (100, false, false, false), (200, true, false, false), (300, false, false, false), (60_000, false, true, false)];
        assert_eq!(correr(&ida), [Empezar]);
        let mut fin = ida.to_vec();
        fin.extend([(61_000, true, false, false), (61_100, true, false, false), (61_200, false, false, false)]);
        assert_eq!(correr(&fin), [Empezar, Terminar]);
        let mut esc = ida.to_vec();
        esc.push((61_000, false, true, true));
        assert_eq!(correr(&esc), [Empezar, Cancelar]);
        let mut tope = ida.to_vec();
        tope.push((MAXIMO + 1_000, false, false, false));
        assert_eq!(correr(&tope), [Empezar, Terminar]);
    }
}
