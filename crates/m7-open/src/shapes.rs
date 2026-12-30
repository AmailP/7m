//! A shapefile as far as a surveyed map needs it: shapes whose corners have a height (`.shp`), and one
//! column of the table that says what each is (`.dbf`). Its form is its maker's published description of 1998.

/// A shape's parts, each its corners in turn: x, y and height as the file has them. None: an empty shape.
pub type Shape = Vec<Vec<[f64; 3]>>;

fn four(b: &[u8], at: usize) -> Result<[u8; 4], String> {
    at.checked_add(4).and_then(|to| b.get(at..to)).map(|v| v.try_into().unwrap()).ok_or("it ends too soon".into())
}

/// A whole number that counts something, its lowest byte first.
fn count(b: &[u8], at: usize) -> Result<usize, String> {
    usize::try_from(i32::from_le_bytes(four(b, at)?)).map_err(|_| "a count below nought".into())
}

/// `n` numbers of eight bytes.
fn numbers(b: &[u8], at: usize, n: usize) -> Result<Vec<f64>, String> {
    let to = n.checked_mul(8).and_then(|l| at.checked_add(l));
    let b = to.and_then(|to| b.get(at..to)).ok_or("it ends too soon")?;
    Ok(b.chunks_exact(8).map(|v| f64::from_le_bytes(v.try_into().unwrap())).collect())
}

/// The shapes of a `.shp`, in their order.
pub fn shapes(b: &[u8]) -> Result<Vec<Shape>, String> {
    let mut out = Vec::new();
    let mut at = 100;
    while at < b.len() {
        let long = u32::from_be_bytes(four(b, at + 4)?) as usize * 2;
        let end = (at + 8).checked_add(long).filter(|e| *e <= b.len()).ok_or("it ends too soon")?;
        out.push(shape(&b[at + 8..end]).map_err(|e| format!("shape {}: {e}", out.len() + 1))?);
        at = end;
    }
    Ok(out)
}

fn shape(b: &[u8]) -> Result<Shape, String> {
    match count(b, 0)? {
        0 => Ok(Vec::new()),
        // a point
        11 => numbers(b, 4, 3).map(|v| vec![vec![[v[0], v[1], v[2]]]]),
        // a line, an area: its box, how many parts and corners, where each part begins, the corners,
        // the least and the most height, the heights
        13 | 15 => {
            let (parts, corners) = (count(b, 36)?, count(b, 40)?);
            let xy = parts.checked_mul(4).and_then(|p| p.checked_add(44)).ok_or("it ends too soon")?;
            let flat = numbers(b, xy, corners.checked_mul(2).ok_or("it ends too soon")?)?;
            let high = numbers(b, xy + 16 * corners + 16, corners)?;
            let mut firsts = (0..parts).map(|n| count(b, 44 + 4 * n)).collect::<Result<Vec<_>, _>>()?;
            firsts.push(corners);
            if firsts[0] != 0 || firsts.windows(2).any(|w| w[0] > w[1]) {
                return Err("parts that do not follow each other".into());
            }
            Ok(firsts.windows(2).map(|w| (w[0]..w[1]).map(|n| [flat[2 * n], flat[2 * n + 1], high[n]]).collect()).collect())
        }
        1 | 3 | 5 | 8 => Err("a shape without heights".into()),
        k => Err(format!("a shape of kind {k}, which this baker does not read")),
    }
}

/// The column of this name of a `.dbf`, row by row, without the blanks round each.
pub fn column(b: &[u8], name: &str) -> Result<Vec<String>, String> {
    let head = b.get(..32).ok_or("no table")?;
    let short = |n: usize| u16::from_le_bytes([head[n], head[n + 1]]) as usize;
    let (rows, begin, long) = (count(b, 4)?, short(8), short(10));
    // (a row's first byte says whether it was struck out)
    let mut at = 1;
    let mut field = None;
    for f in b.get(32..begin).ok_or("it ends too soon")?.chunks_exact(32).take_while(|f| f[0] != 0x0d) {
        let is = String::from_utf8_lossy(&f[..11]).split('\0').next().unwrap_or("").eq_ignore_ascii_case(name);
        if is && field.replace(at..at + f[16] as usize).is_some() {
            return Err(format!("two fields '{name}'"));
        }
        at += f[16] as usize;
    }
    let field = field.filter(|f| f.end <= long).ok_or(format!("no field '{name}'"))?;
    let all = rows.checked_mul(long).and_then(|l| b.get(begin..begin.checked_add(l)?)).ok_or("it ends too soon")?;
    if all.chunks_exact(long).any(|r| r[0] == b'*') {
        return Err("a row that is struck out: have the file written anew".into());
    }
    Ok(all.chunks_exact(long).map(|r| String::from_utf8_lossy(&r[field.clone()]).trim().to_string()).collect())
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A `.shp` of these shapes, of one kind (11 a point, 13 a line, 15 an area), each of one part.
    pub fn shp(kind: i32, all: &[Vec<[f64; 3]>]) -> Vec<u8> {
        let eight = |v: &[f64]| v.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>();
        let mut b = vec![0; 100];
        for (n, s) in all.iter().enumerate() {
            let mut r = kind.to_le_bytes().to_vec();
            if kind == 11 {
                r.extend(eight(&[s[0][0], s[0][1], s[0][2], 0.0]));
            } else {
                r.extend([0; 32]);
                r.extend([1i32, s.len() as i32, 0].iter().flat_map(|v| v.to_le_bytes()));
                r.extend(eight(&s.iter().flat_map(|p| [p[0], p[1]]).collect::<Vec<_>>()));
                r.extend([0; 16]);
                r.extend(eight(&s.iter().map(|p| p[2]).collect::<Vec<_>>()));
            }
            b.extend((n as u32 + 1).to_be_bytes());
            b.extend((r.len() as u32 / 2).to_be_bytes());
            b.extend(r);
        }
        b[..4].copy_from_slice(&9994u32.to_be_bytes());
        let words = b.len() as u32 / 2;
        b[24..28].copy_from_slice(&words.to_be_bytes());
        b[28..32].copy_from_slice(&1000i32.to_le_bytes());
        b[32..36].copy_from_slice(&kind.to_le_bytes());
        b
    }

    /// A `.dbf` with a number and a code for each row.
    pub fn dbf(codes: &[&str]) -> Vec<u8> {
        let mut b = vec![0u8; 32];
        b[0] = 3;
        b[4..8].copy_from_slice(&(codes.len() as u32).to_le_bytes());
        b[8..10].copy_from_slice(&97u16.to_le_bytes());
        b[10..12].copy_from_slice(&15u16.to_le_bytes());
        for (name, long) in [(&b"ID"[..], 4u8), (b"code", 10)] {
            let mut f = [0u8; 32];
            f[..name.len()].copy_from_slice(name);
            f[11] = b'C';
            f[16] = long;
            b.extend(f);
        }
        b.push(0x0d);
        codes.iter().enumerate().for_each(|(n, c)| b.extend(format!(" {n:4}{c:10}").bytes()));
        b.push(0x1a);
        b
    }

    #[test]
    fn shapes_and_their_codes_are_read() {
        let line = vec![[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]];
        assert_eq!(shapes(&shp(13, &[line.clone(), line.clone()])).unwrap(), [vec![line.clone()], vec![line.clone()]]);
        assert_eq!(shapes(&shp(11, &[vec![[7.0, 8.0, 9.0]]])).unwrap(), [vec![vec![[7.0, 8.0, 9.0]]]]);
        // Two parts: where the second begins is said.
        let mut two = shp(13, &[line.clone()]);
        two.splice(108 + 44 + 4..108 + 44 + 4, 1i32.to_le_bytes());
        two[108 + 36] = 2;
        two[107] += 2;
        assert_eq!(shapes(&two).unwrap(), [line.iter().map(|p| vec![*p]).collect::<Vec<_>>()]);
        assert_eq!(column(&dbf(&["H1", "R2"]), "CODE").unwrap(), ["H1", "R2"]);
    }

    #[test]
    fn what_is_broken_or_has_no_heights_is_refused() {
        let line = vec![[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]];
        assert!(shapes(&shp(3, &[line.clone()])).unwrap_err().contains("without heights"));
        assert!(shapes(&shp(31, &[line.clone()])).unwrap_err().contains("kind 31"));
        let (good, table) = (shp(13, &[line]), dbf(&["H1", "R2"]));
        // Cut short anywhere, or with any one byte wrong: a fault or other shapes, never a stop.
        for n in 101..good.len() {
            assert!(shapes(&good[..n]).is_err(), "{n}");
        }
        for (n, v) in (100..good.len()).flat_map(|n| [0, 1, 127, 128, 255].map(|v| (n, v))) {
            let mut b = good.clone();
            b[n] = v;
            let _ = shapes(&b);
        }
        for (n, v) in (0..table.len()).flat_map(|n| [0, 1, 127, 128, 255].map(|v| (n, v))) {
            let mut b = table.clone();
            b[n] = v;
            let _ = (column(&b, "code"), column(&table[..n], "code"));
        }
        assert!(column(&table, "kind").unwrap_err().contains("no field 'kind'"));
        let mut struck = table.clone();
        struck[97] = b'*';
        assert!(column(&struck, "code").unwrap_err().contains("struck out"));
    }
}
