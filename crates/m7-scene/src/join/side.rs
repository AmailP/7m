//! Work whose parts need nothing of each other, done side by side.

/// `f` of each item, in the items' order. On as many threads as the machine has cores, 8 at most (bricks
/// beside each other are joined at the same time too), and one after the other in a browser.
pub fn each<T: Sync, U: Send>(items: &[T], f: impl Fn(&T) -> U + Sync) -> Vec<U> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        use std::sync::atomic::{AtomicUsize, Ordering};
        /// Taken at a time: the parts are of very different sizes.
        const TAKEN: usize = 4;
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(8).min(items.len() / TAKEN);
        if threads > 1 {
            let next = AtomicUsize::new(0);
            let run = || {
                let mut out = Vec::new();
                loop {
                    let from = next.fetch_add(TAKEN, Ordering::Relaxed);
                    let Some(part) = items.get(from..items.len().min(from + TAKEN)).filter(|p| !p.is_empty()) else { break out };
                    out.push((from, part.iter().map(&f).collect::<Vec<U>>()));
                }
            };
            let mut parts: Vec<(usize, Vec<U>)> = std::thread::scope(|sc| {
                let of: Vec<_> = (1..threads).map(|_| sc.spawn(run)).collect();
                let mut own = run();
                own.extend(of.into_iter().flat_map(|h| h.join().unwrap()));
                own
            });
            parts.sort_unstable_by_key(|p| p.0);
            return parts.into_iter().flat_map(|p| p.1).collect();
        }
    }
    items.iter().map(f).collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn each_keeps_the_order() {
        for n in [0, 1, 3, 4, 9, 1001] {
            let v: Vec<usize> = (0..n).collect();
            assert_eq!(super::each(&v, |i| i * i), v.iter().map(|i| i * i).collect::<Vec<_>>());
        }
    }
}
