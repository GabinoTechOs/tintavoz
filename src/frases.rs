//! De palabras con su tiempo a frases, y de frases a texto y subtítulos.

/// Segundos desde el principio del archivo.
#[derive(Clone, Debug, PartialEq)]
pub struct Palabra {
    pub texto: String,
    pub desde: f64,
    pub hasta: f64,
}

pub struct Frase {
    pub desde: f64,
    pub hasta: f64,
    /// Lo que se ve y se corrige en la ventana.
    pub texto: String,
    /// Lo que se oyó, con el tiempo de cada palabra.
    oidas: Vec<Palabra>,
}

/// Un silencio así separa frases aunque falte el punto.
const PAUSA: f64 = 2.0;
/// A partir de aquí vale cortar en una coma; y a partir de aquí, donde sea.
const LARGA: usize = 180;
const MUY_LARGA: usize = 280;
/// Lo habitual en subtítulos: dos líneas de 42 letras, siete segundos como mucho.
const ANCHO: usize = 42;
const DURA: f64 = 7.0;
const DURA_MIN: f64 = 1.0;
const ABREVIATURAS: [&str; 12] = ["sr.", "sra.", "srta.", "sres.", "dr.", "dra.", "d.", "dña.", "ud.", "uds.", "prof.", "núm."];

#[derive(Default)]
pub struct Juntador(Vec<Palabra>);

impl Juntador {
    /// Añade una palabra; si con ella empieza otra frase, devuelve la que acaba.
    pub fn meter(&mut self, p: Palabra) -> Option<Frase> {
        let corta = self.0.last().is_some_and(|u| {
            let letras: usize = self.0.iter().map(|x| x.texto.chars().count() + 1).sum();
            (cierra(&u.texto) && !p.texto.starts_with(char::is_lowercase)) || p.desde - u.hasta > PAUSA || letras > MUY_LARGA || (letras > LARGA && u.texto.ends_with([',', ';', ':']))
        });
        let hecha = if corta { self.acabar() } else { None };
        self.0.push(p);
        hecha
    }

    pub fn acabar(&mut self) -> Option<Frase> {
        let oidas = std::mem::take(&mut self.0);
        Some(Frase { desde: oidas.first()?.desde, hasta: oidas.last()?.hasta, texto: juntar(&oidas), oidas })
    }
}

fn cierra(x: &str) -> bool {
    let x = x.trim_end_matches(['»', '"', ')']);
    x.ends_with(['?', '!', '…']) || (x.ends_with('.') && !ABREVIATURAS.contains(&x.to_lowercase().as_str()))
}

fn juntar(p: &[Palabra]) -> String {
    p.iter().map(|x| x.texto.as_str()).collect::<Vec<_>>().join(" ")
}

impl Frase {
    /// Las palabras de ahora con su tiempo. Si al corregir cambia cuántas hay, se reparte según las letras.
    fn palabras(&self) -> Vec<Palabra> {
        let t: Vec<&str> = self.texto.split_whitespace().collect();
        if t.len() == self.oidas.len() {
            return t.iter().zip(&self.oidas).map(|(t, o)| Palabra { texto: t.to_string(), ..o.clone() }).collect();
        }
        let total = t.iter().map(|x| x.chars().count() + 1).sum::<usize>().max(1) as f64;
        let mut van = 0;
        let mut tiempo = |n: usize| {
            van += n;
            self.desde + (self.hasta - self.desde) * van as f64 / total
        };
        t.iter().map(|x| Palabra { texto: x.to_string(), desde: tiempo(0), hasta: tiempo(x.chars().count() + 1) }).collect()
    }
}

pub fn reloj(s: f64) -> String {
    let s = s.max(0.0) as u64;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

pub fn txt(frases: &[Frase], con_tiempos: bool) -> String {
    let mut s = String::new();
    for f in frases {
        let t = f.texto.split_whitespace().collect::<Vec<_>>().join(" ");
        if t.is_empty() {
            continue;
        }
        if con_tiempos {
            s += &format!("[{}] ", reloj(f.desde));
        }
        s += &t;
        s += "\r\n";
    }
    s
}

pub fn srt(frases: &[Frase]) -> String {
    let mut carteles: Vec<(f64, f64, String)> = Vec::new();
    for f in frases {
        repartir(&f.palabras(), &mut carteles);
    }
    let mut s = String::new();
    let mut antes = 0.0;
    for i in 0..carteles.len() {
        let desde = carteles[i].0.max(antes);
        // Que dé tiempo a leerlo, sin pisar el siguiente.
        let siguiente = carteles.get(i + 1).map_or(f64::MAX, |x| x.0);
        let hasta = carteles[i].1.max(desde + DURA_MIN).min(siguiente).max(desde + 0.05);
        s += &format!("{}\r\n{} --> {}\r\n{}\r\n\r\n", i + 1, marca(desde), marca(hasta), carteles[i].2);
        antes = hasta;
    }
    s
}

fn marca(s: f64) -> String {
    let ms = (s.max(0.0) * 1000.0).round() as u64;
    format!("{:02}:{:02}:{:02},{:03}", ms / 3_600_000, ms / 60_000 % 60, ms / 1000 % 60, ms % 1000)
}

/// Parte una frase larga en carteles, mejor después de una coma y más o menos por la mitad.
fn repartir(p: &[Palabra], carteles: &mut Vec<(f64, f64, String)>) {
    let (Some(primera), Some(ultima)) = (p.first(), p.last()) else { return };
    let cabe = lineas(p).filter(|_| ultima.hasta - primera.desde <= DURA);
    if let Some(t) = cabe.or_else(|| (p.len() == 1).then(|| primera.texto.clone())) {
        // Una flecha dentro del texto rompería el formato.
        carteles.push((primera.desde, ultima.hasta, t.replace("-->", "→")));
        return;
    }
    let total = juntar(p).chars().count() as f64;
    let mut van = 0;
    let (mut mejor, mut nota) = (1, f64::MIN);
    for i in 1..p.len() {
        van += p[i - 1].texto.chars().count() + 1;
        let signo = if p[i - 1].texto.ends_with([',', ';', ':', '.', '?', '!', '…']) { 0.3 } else { 0.0 };
        let n = signo + (p[i].desde - p[i - 1].hasta).clamp(0.0, 1.0) * 0.3 - (van as f64 / total - 0.5).abs();
        if n > nota {
            (mejor, nota) = (i, n);
        }
    }
    repartir(&p[..mejor], carteles);
    repartir(&p[mejor..], carteles);
}

/// En una o dos líneas parecidas; `None` si no cabe.
fn lineas(p: &[Palabra]) -> Option<String> {
    let t = juntar(p);
    if t.chars().count() <= ANCHO {
        return Some(t);
    }
    let largo = |p: &[Palabra]| juntar(p).chars().count();
    let i = (1..p.len()).min_by_key(|i| largo(&p[..*i]).max(largo(&p[*i..])))?;
    (largo(&p[..i]).max(largo(&p[i..])) <= ANCHO).then(|| format!("{}\r\n{}", juntar(&p[..i]), juntar(&p[i..])))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// Medio segundo por palabra; "|3" es una pausa de tres segundos.
    fn decir(x: &str) -> Vec<Frase> {
        let (mut j, mut t, mut frases) = (Juntador::default(), 0.0, Vec::new());
        for w in x.split(' ') {
            if let Some(s) = w.strip_prefix('|') {
                t += s.parse::<f64>().unwrap();
                continue;
            }
            frases.extend(j.meter(Palabra { texto: w.into(), desde: t, hasta: t + 0.4 }));
            t += 0.5;
        }
        frases.extend(j.acabar());
        frases
    }

    fn textos(x: &str) -> Vec<String> {
        decir(x).into_iter().map(|f| f.texto).collect()
    }

    #[test]
    fn separa_frases() {
        assert_eq!(textos("Hola a todos. ¿Qué tal? Bien."), ["Hola a todos.", "¿Qué tal?", "Bien."]);
        assert_eq!(textos("El Sr. Pérez vino. 3 veces."), ["El Sr. Pérez vino.", "3 veces."]);
        assert_eq!(textos("Espera… que voy"), ["Espera… que voy"]);
        assert_eq!(textos("sin punto |3 otra cosa"), ["sin punto", "otra cosa"]);
        let larga = "palabra ".repeat(200);
        assert!(textos(larga.trim()).iter().all(|t| t.chars().count() <= MUY_LARGA + 10));
        assert!(Juntador::default().acabar().is_none());
        let f = decir("Uno dos. |1 Tres.");
        assert_eq!((f[1].desde, f[1].hasta), (2.0, 2.4));
    }

    #[test]
    fn formato_srt() {
        assert_eq!(marca(3_725.0426), "01:02:05,043");
        assert_eq!(marca(59.9996), "00:01:00,000");
        assert_eq!(srt(&decir("Hola a todos. |3 Adiós.")), "1\r\n00:00:00,000 --> 00:00:01,400\r\nHola a todos.\r\n\r\n2\r\n00:00:04,500 --> 00:00:05,500\r\nAdiós.\r\n\r\n");
        assert_eq!(srt(&[]), "");
    }

    #[test]
    fn subtitulos_legibles_y_sin_pisarse() {
        let x = "Esta es una frase bastante larga, con sus comas, que no cabe de ninguna manera en un solo cartel, así que hay que partirla por donde menos moleste al que la lee. Sí. No. |2 Supercalifragilisticoespialidosamenteincreíblementelarguísima.";
        let s = srt(&decir(x));
        let mut antes = 0.0;
        let hora = |x: &str| x.split([':', ',']).map(|n| n.parse::<f64>().unwrap()).zip([3600.0, 60.0, 1.0, 0.001]).map(|(a, b)| a * b).sum::<f64>();
        let mut dicho = Vec::new();
        for (i, c) in s.trim_end().split("\r\n\r\n").enumerate() {
            let l: Vec<&str> = c.split("\r\n").collect();
            assert_eq!(l[0], (i + 1).to_string());
            let (a, b) = l[1].split_once(" --> ").unwrap();
            assert!(hora(a) >= antes && hora(b) > hora(a), "{c}");
            antes = hora(b);
            assert!(l.len() <= 4 && l[2..].iter().all(|x| x.chars().count() <= ANCHO || !x.contains(' ')), "{c}");
            dicho.extend(l[2..].iter().map(|x| x.to_string()));
        }
        assert_eq!(dicho.join(" "), x.replace("|2 ", ""));
    }

    #[test]
    fn corregir_conserva_los_tiempos() {
        let mut f = decir("Uno dos |1 tres.").remove(0);
        f.texto = "Uno dos cuatro.".into();
        assert_eq!(f.palabras()[2].desde, 2.0);
        f.texto = "Uno\ndos y tres.".into();
        let p = f.palabras();
        assert_eq!((p.len(), p[0].desde), (4, 0.0));
        assert!((p[3].hasta - f.hasta).abs() < 1e-9 && p.windows(2).all(|v| v[0].hasta <= v[1].desde + 1e-9));
        f.texto = "  ".into();
        assert_eq!((srt(std::slice::from_ref(&f)), txt(&[f], true)), (String::new(), String::new()));
    }

    #[test]
    fn texto_con_y_sin_tiempos() {
        let f = decir("Hola. |4000 Adiós.");
        assert_eq!(txt(&f, true), "[0:00] Hola.\r\n[1:06:40] Adiós.\r\n");
        assert_eq!(txt(&f, false), "Hola.\r\nAdiós.\r\n");
    }
}
