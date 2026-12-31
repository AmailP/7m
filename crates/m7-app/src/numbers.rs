//! Numbers as they are written on the command line, with words for what is wrong.

// (No trimming: the readers parse the value as it is, so a check that trimmed would pass
// " 600" and the reader would then ignore it.)
pub fn one(v: &str) -> Result<f64, String> {
    v.parse::<f64>()
        .ok()
        .filter(|x| x.is_finite())
        .ok_or_else(|| format!("'{v}' is not a number"))
}

/// `n` numbers separated by commas (any of the counts in `n`; spaces round each are
/// allowed, as their readers trim them).
pub fn several(v: &str, n: &[usize]) -> Result<Vec<f64>, String> {
    let parts: Vec<&str> = v.split(',').collect();
    let want = n
        .iter()
        .map(|k| k.to_string())
        .collect::<Vec<_>>()
        .join(" or ");
    if !n.contains(&parts.len()) {
        return Err(format!(
            "'{v}' has {} comma-separated numbers, not {want}",
            parts.len()
        ));
    }
    parts.iter().map(|p| one(p.trim())).collect()
}
