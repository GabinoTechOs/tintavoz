//! De lo que oye el motor a lo que se escribe: órdenes habladas y diccionario.

#[derive(Debug, PartialEq)]
pub enum Orden {
    Escribir(String),
    Borrar,
    Nada,
}

/// (lo que se dice, lo que se escribe). Las más largas van primero.
const SIGNOS: [(&str, &str); 14] = [
    ("punto y aparte", ".\n"),
    ("punto y seguido", "."),
    ("punto y coma", ";"),
    ("nueva línea", "\n"),
    ("nueva linea", "\n"),
    ("salto de línea", "\n"),
    ("salto de linea", "\n"),
    ("nuevo párrafo", "\n\n"),
    ("nuevo parrafo", "\n\n"),
    ("abrir comillas", "«"),
    ("cerrar comillas", "»"),
    ("abrir paréntesis", "("),
    ("cerrar paréntesis", ")"),
    ("puntos suspensivos", "…"),
];

pub fn preparar(oido: &str, diccionario: &[(String, String)]) -> Orden {
    let limpio = oido.trim();
    let pelado: String = limpio.to_lowercase().chars().filter(|c| c.is_alphanumeric() || *c == ' ').collect();
    match pelado.trim() {
        "" => return Orden::Nada,
        "borra eso" | "borrar eso" | "bórralo" | "borra esto" => return Orden::Borrar,
        _ => {}
    }
    let mut t = limpio.to_string();
    for (dicho, signo) in SIGNOS {
        t = poner_signo(&t, dicho, signo);
    }
    for (dicho, escrito) in diccionario {
        t = cambiar(&t, dicho.trim(), escrito.trim());
    }
    t = abrir_signos(&mayusculas(&t));
    if t.is_empty() { Orden::Nada } else { Orden::Escribir(t) }
}

/// Lo dicho en un archivo no son órdenes: solo tus palabras y los signos que falten.
pub fn de_archivo(oido: &str, diccionario: &[(String, String)]) -> String {
    let t = diccionario.iter().fold(oido.trim().to_string(), |t, (dicho, escrito)| cambiar(&t, dicho.trim(), escrito.trim()));
    abrir_signos(&t)
}

fn igual(a: char, b: char) -> bool {
    a == b || a.to_lowercase().eq(b.to_lowercase())
}

/// Dónde está `que` como palabras enteras, sin mirar mayúsculas: [desde, hasta) en caracteres.
fn buscar(t: &[char], que: &[char], desde: usize) -> Option<usize> {
    if que.is_empty() || t.len() < que.len() {
        return None;
    }
    (desde..=t.len() - que.len()).find(|&i| {
        let j = i + que.len();
        t[i..j].iter().zip(que).all(|(a, b)| igual(*a, *b)) && (i == 0 || !t[i - 1].is_alphanumeric()) && (j == t.len() || !t[j].is_alphanumeric())
    })
}

/// Cambia la orden por su signo y quita las comas y puntos que el motor pone alrededor.
fn poner_signo(t: &str, dicho: &str, signo: &str) -> String {
    let mut t: Vec<char> = t.chars().collect();
    let que: Vec<char> = dicho.chars().collect();
    let abre = matches!(signo, "«" | "(");
    let salto = signo.ends_with('\n');
    let mut desde = 0;
    while let Some(i) = buscar(&t, &que, desde) {
        let (mut a, mut b) = (i, i + que.len());
        while a > 0 && (t[a - 1] == ' ' || t[a - 1] == ',') {
            a -= 1;
        }
        // Un signo que cierra frase sustituye al que hubiera; un salto respeta "¿Vienes?".
        while a > 0 && t[a - 1] == '.' && signo.starts_with(['.', ';', '…']) {
            a -= 1;
        }
        while b < t.len() && matches!(t[b], ',' | '.') {
            b += 1;
        }
        while b < t.len() && t[b] == ' ' {
            b += 1;
        }
        let mut nuevo = String::new();
        if abre && a > 0 && t[a - 1] != '\n' {
            nuevo.push(' ');
        }
        let ya_cierra = a > 0 && matches!(t[a - 1], '?' | '!' | '…' | '.');
        nuevo.push_str(if ya_cierra && signo == ".\n" { "\n" } else { signo });
        if !abre && !salto && b < t.len() {
            nuevo.push(' ');
        }
        let nuevo: Vec<char> = nuevo.chars().collect();
        desde = a + nuevo.len();
        t.splice(a..b, nuevo);
    }
    t.into_iter().collect()
}

fn cambiar(t: &str, dicho: &str, escrito: &str) -> String {
    let mut t: Vec<char> = t.chars().collect();
    let que: Vec<char> = dicho.chars().collect();
    let nuevo: Vec<char> = escrito.chars().collect();
    let mut desde = 0;
    while let Some(i) = buscar(&t, &que, desde) {
        t.splice(i..i + que.len(), nuevo.iter().copied());
        desde = i + nuevo.len();
    }
    t.into_iter().collect()
}

/// Pone el "¿" o "¡" que falte al principio de la frase.
fn abrir_signos(t: &str) -> String {
    let mut t: Vec<char> = t.chars().collect();
    for (abre, cierra) in [('¿', '?'), ('¡', '!')] {
        let mut i = 0;
        let mut inicio = 0;
        while i < t.len() {
            if t[i] == cierra && !t[inicio..i].contains(&abre) {
                if let Some(k) = (inicio..i).find(|k| t[*k].is_alphanumeric()) {
                    t.insert(k, abre);
                    i += 1;
                }
            }
            // Un punto entre cifras (3.5) no acaba la frase.
            if matches!(t[i], '\n' | '?' | '!' | '…') || (t[i] == '.' && t.get(i + 1).is_none_or(|c| c.is_whitespace())) {
                inicio = i + 1;
            }
            i += 1;
        }
    }
    t.into_iter().collect()
}

/// Mayúscula después de cada salto o punto puesto por una orden.
fn mayusculas(t: &str) -> String {
    let mut salida = String::with_capacity(t.len());
    let mut toca = false;
    for c in t.chars() {
        if toca && c.is_alphabetic() {
            salida.extend(c.to_uppercase());
            toca = false;
        } else {
            if c == '\n' {
                toca = true;
            } else if c.is_alphanumeric() {
                toca = false;
            }
            salida.push(c);
        }
    }
    salida
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn escrito(x: &str) -> String {
        match preparar(x, &[("beloz".into(), "Veloz".into()), ("bordón estudio".into(), "Bordón Studio".into())]) {
            Orden::Escribir(t) => t,
            otra => panic!("{otra:?}"),
        }
    }

    #[test]
    fn ordenes() {
        assert_eq!(escrito("Hola, punto y aparte. qué tal"), "Hola.\nQué tal");
        assert_eq!(escrito("Uno. Punto y aparte. Dos."), "Uno.\nDos.");
        assert_eq!(escrito("¿Vienes? Punto y aparte, te espero."), "¿Vienes?\nTe espero.");
        assert_eq!(escrito("Lista, nueva línea, pan, nueva línea, leche."), "Lista\nPan\nLeche.");
        assert_eq!(escrito("Dijo abrir comillas hola cerrar comillas y se fue."), "Dijo «hola» y se fue.");
        assert_eq!(escrito("Vino, punto y coma, luego se fue."), "Vino; luego se fue.");
        assert_eq!(escrito("Fin punto y aparte"), "Fin.\n");
    }

    #[test]
    fn borrar_solo_si_es_lo_unico() {
        assert_eq!(preparar("Borra eso.", &[]), Orden::Borrar);
        assert_eq!(escrito("Borra eso de la lista."), "Borra eso de la lista.");
        assert_eq!(preparar(" . ", &[]), Orden::Nada);
    }

    #[test]
    fn en_un_archivo_no_hay_ordenes() {
        let d = [("beloz".to_string(), "Veloz".to_string())];
        assert_eq!(de_archivo("Borra eso.", &d), "Borra eso.");
        assert_eq!(de_archivo("Dijo punto y aparte, nueva línea. Viene beloz?", &d), "Dijo punto y aparte, nueva línea. ¿Viene Veloz?");
    }

    #[test]
    fn diccionario_por_palabras() {
        assert_eq!(escrito("Abre Beloz y bordón estudio."), "Abre Veloz y Bordón Studio.");
        assert_eq!(escrito("Los belozes no."), "Los belozes no.");
        assert_eq!(cambiar("a a", "a", "a a"), "a a a a");
        assert_eq!(cambiar("nada", "", "x"), "nada");
    }

    #[test]
    fn abre_los_signos_que_faltan() {
        assert_eq!(escrito("Hola. Vienes a las 3.30? Vale."), "Hola. ¿Vienes a las 3.30? Vale.");
        assert_eq!(escrito("Hola, ¿vienes? Qué bien!"), "Hola, ¿vienes? ¡Qué bien!");
        assert_eq!(abrir_signos("?"), "?");
    }
}
