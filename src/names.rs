//! Matching a name the user typed (`--task`, `stats --task`) against known
//! names, with the same rule everywhere.

/// Outcome of matching a typed name against candidates.
#[derive(Debug, PartialEq, Eq)]
pub enum Match<T> {
    Found(T),
    None,
    /// Several candidates contain the query and none equals it.
    Ambiguous(Vec<T>),
}

/// A candidate equal to the query (ignoring case) wins. Otherwise the query
/// must be contained in exactly one candidate. Each candidate is a key (an
/// index, a name) paired with the name to match on.
pub fn resolve<'a, T>(candidates: impl IntoIterator<Item = (T, &'a str)>, query: &str) -> Match<T> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return Match::None;
    }

    let mut contains = Vec::new();
    for (key, name) in candidates {
        let name = name.to_lowercase();
        if name == query {
            return Match::Found(key);
        }
        if name.contains(&query) {
            contains.push(key);
        }
    }
    match contains.len() {
        0 => Match::None,
        1 => Match::Found(contains.remove(0)),
        _ => Match::Ambiguous(contains),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names<'a>(list: &[&'a str]) -> Vec<(&'a str, &'a str)> {
        list.iter().map(|n| (*n, *n)).collect()
    }

    #[test]
    fn exact_match_ignores_case_and_beats_substrings() {
        let c = names(&["Write docs for API", "Write docs"]);
        assert_eq!(resolve(c, "write DOCS"), Match::Found("Write docs"));
    }

    #[test]
    fn unique_substring_matches() {
        let c = names(&["Email", "Write docs"]);
        assert_eq!(resolve(c, "mail"), Match::Found("Email"));
    }

    #[test]
    fn several_substring_matches_are_ambiguous() {
        let c = names(&["Write docs", "Write tests", "Email"]);
        assert_eq!(
            resolve(c, "write"),
            Match::Ambiguous(vec!["Write docs", "Write tests"])
        );
    }

    #[test]
    fn no_match_or_blank_query_finds_nothing() {
        assert_eq!(resolve(names(&["Email"]), "docs"), Match::None);
        assert_eq!(resolve(names(&["Email"]), "  "), Match::None);
    }
}
