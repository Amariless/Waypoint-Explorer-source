//! Búsqueda que perdona errores de tecleo. Solo se usa cuando la búsqueda normal no encuentra
//! nada, y es estricta a propósito: es preferible no mostrar nada a mostrar cosas sin relación.
//!
//! Reglas, por cada palabra escrita:
//! - Menos de 4 letras, o con números: tiene que estar tal cual (si no, «2025» traería «2024»).
//! - 4 letras: una letra de más, de menos o dos cambiadas de lugar. Nunca una por otra
//!   («casa» no trae «caja»).
//! - 5 a 8 letras: un error. 9 o más: dos.
//! - A medio escribir (solo el comienzo de la palabra): un error como mucho, y no de letra
//!   cambiada por otra.
//! - La primera letra tiene que coincidir (o estar cambiada de lugar con la segunda).
use crate::fs_ops::fold_search;

/// Errores que se perdonan a una palabra, y cuánto cuesta cambiar una letra por otra.
fn tolerance(word: &[char]) -> (usize, usize) {
    if word.len() < 4 || word.iter().any(|c| c.is_ascii_digit()) {
        (0, 1)
    } else if word.len() == 4 {
        (1, 2)
    } else if word.len() < 9 {
        (1, 1)
    } else {
        (2, 1)
    }
}

/// Distancia entre `word` y cada comienzo de `token` (posición j = primeras j letras). Letra de
/// más o de menos y dos vecinas cambiadas de lugar cuestan 1.
fn distances(word: &[char], token: &[char], substitution: usize) -> Vec<usize> {
    let n = token.len();
    let mut before: Vec<usize> = vec![0; n + 1];
    let mut previous: Vec<usize> = (0..=n).collect();
    let mut current: Vec<usize> = vec![0; n + 1];
    for i in 1..=word.len() {
        current[0] = i;
        for j in 1..=n {
            let change = if word[i - 1] == token[j - 1] { 0 } else { substitution };
            let mut best = (previous[j] + 1).min(current[j - 1] + 1).min(previous[j - 1] + change);
            if i > 1 && j > 1 && word[i - 1] == token[j - 2] && word[i - 2] == token[j - 1] {
                best = best.min(before[j - 2] + 1);
            }
            current[j] = best;
        }
        std::mem::swap(&mut before, &mut previous);
        std::mem::swap(&mut previous, &mut current);
    }
    previous
}

/// Errores que separan la palabra escrita de una palabra del nombre; `None` si no se parecen.
fn word_cost(word: &[char], token: &[char]) -> Option<usize> {
    let (max, substitution) = tolerance(word);
    if max == 0 || token.len() + max < word.len() {
        return None;
    }
    let same_start = token.first() == word.first() || (token.len() > 1 && token[0] == word[1] && token[1] == word[0]);
    if !same_start {
        return None;
    }
    // Solo interesa el comienzo del token hasta el largo de la palabra y lo que se perdona.
    let limit = token.len().min(word.len() + max);
    let row = distances(word, &token[..limit], substitution);
    let mut best = usize::MAX;
    // La palabra entera del nombre (o su singular).
    if token.len() <= limit {
        best = best.min(row[token.len()]);
    }
    if token.last() == Some(&'s') && token.len() - 1 <= limit {
        best = best.min(row[token.len() - 1]);
    }
    // Palabras largas: también vale el comienzo (se escribió solo una parte), con menos margen.
    if word.len() >= 6 && limit >= word.len() {
        let row = distances(word, &token[..limit], 2);
        if let Some(near) = row[word.len()..=limit].iter().copied().min().filter(|d| *d <= 1) {
            best = best.min(near);
        }
    }
    (best <= max).then_some(best)
}

/// Palabras de un nombre: separa por signos, por cambio de minúscula a mayúscula y entre letras
/// y números. Agrega el nombre entero sin separadores, por si se escribió todo junto.
fn tokens(name: &str) -> Vec<Vec<char>> {
    let mut out: Vec<Vec<char>> = Vec::new();
    let mut word = String::new();
    let mut last: Option<char> = None;
    for c in name.chars() {
        let cut = !c.is_alphanumeric()
            || last.is_some_and(|l| (l.is_lowercase() && c.is_uppercase()) || (l.is_alphanumeric() && l.is_numeric() != c.is_numeric()));
        if cut && !word.is_empty() {
            out.push(fold_search(&word).chars().collect());
            word.clear();
        }
        if c.is_alphanumeric() {
            word.push(c);
        }
        last = Some(c);
    }
    if !word.is_empty() {
        out.push(fold_search(&word).chars().collect());
    }
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    let joined: Vec<char> = fold_search(stem).chars().filter(|c| c.is_alphanumeric()).collect();
    if joined.len() >= 8 && !out.contains(&joined) {
        out.push(joined);
    }
    out
}

/// Lo que se escribió, ya preparado para compararlo con muchos nombres.
pub struct Query(Vec<Vec<char>>);

impl Query {
    /// `None` si no hay nada que perdonar (ninguna palabra admite errores).
    pub fn new(text: &str) -> Option<Query> {
        if text.contains(['*', '?']) {
            return None;
        }
        let words: Vec<Vec<char>> = fold_search(text).split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(|w| w.chars().collect()).collect();
        words.iter().any(|w| tolerance(w).0 > 0).then_some(Query(words))
    }

    /// Cuántos errores hay que perdonar para que el nombre coincida; `None` si no se parece.
    /// Todas las palabras tienen que estar.
    pub fn cost(&self, name: &str) -> Option<usize> {
        let folded = fold_search(name);
        let mut parts: Option<Vec<Vec<char>>> = None;
        let mut total = 0;
        for word in &self.0 {
            let text: String = word.iter().collect();
            if folded.contains(&text) {
                continue;
            }
            let parts = parts.get_or_insert_with(|| tokens(name));
            total += parts.iter().filter_map(|t| word_cost(word, t)).min()?;
        }
        Some(total)
    }
}

#[cfg(test)]
mod tests {
    use super::Query;

    fn found(query: &str, name: &str) -> bool {
        Query::new(query).is_some_and(|q| q.cost(name).is_some())
    }

    #[test]
    fn perdona_errores_de_tecleo() {
        for (query, name) in [
            ("documnetos", "Documentos"),
            ("documetos", "Documentos"),
            ("fotso", "Fotos de la playa"),
            ("carpta", "Carpetas viejas"),
            ("wayponit", "waypoint-explorer"),
            ("presupesto", "Presupuesto2026.xlsx"),
            ("vacasiones", "fotos_vacaciones.zip"),
            ("mincraft", "Minecraft"),
            ("informe fnal", "Informe final.pdf"),
            ("explorr", "FileExplorer.png"),
            ("musica", "Músicas"),
            ("documne", "Documentos"),
            ("waypontexplorer", "waypoint-explorer.desktop"),
        ] {
            assert!(found(query, name), "«{query}» debería encontrar «{name}»");
        }
    }

    #[test]
    fn no_trae_cosas_sin_relacion() {
        for (query, name) in [
            ("casa", "cascada.png"),
            ("casa", "caja.txt"),
            ("moto", "foto.jpg"),
            ("gato", "datos"),
            ("sol", "sal.txt"),
            ("2025", "informe 2024.pdf"),
            ("perro", "cerro.jpg"),
            ("factura", "fractal.png"),
            ("informe final", "informe.pdf"),
            ("video", "vida.txt"),
            ("proyecto", "protector.txt"),
            ("camisa", "camino.jpg"),
            ("pintura", "puntuar.txt"),
        ] {
            assert!(!found(query, name), "«{query}» no debería encontrar «{name}»");
        }
    }

    #[test]
    fn los_comodines_y_las_palabras_cortas_no_se_corrigen() {
        assert!(Query::new("*.png").is_none());
        assert!(Query::new("ab 12").is_none());
    }
}
