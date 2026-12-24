//! Lua's own ways, where the port has to do as Lua does to come out the same: its sort (not
//! stable: equal items end up in the order its quicksort leaves them), floor division and modulo.

/// Lua 5.4's table.sort (ltablib.c's auxsort and partition, the pivot in the middle as Lua takes it
/// without randomizing): `lt(a, b)` is the order function.
pub fn lua_sort<T, F: FnMut(&T, &T) -> bool>(v: &mut [T], mut lt: F) {
    if v.len() > 1 {
        aux(v, 0, v.len() - 1, &mut lt);
    }
}

fn aux<T, F: FnMut(&T, &T) -> bool>(a: &mut [T], mut lo: usize, mut up: usize, lt: &mut F) {
    while lo < up {
        if lt(&a[up], &a[lo]) {
            a.swap(lo, up);
        }
        if up - lo == 1 {
            break;
        }
        let mut p = (lo + up) / 2;
        if lt(&a[p], &a[lo]) {
            a.swap(p, lo);
        } else if lt(&a[up], &a[p]) {
            a.swap(p, up);
        }
        if up - lo == 2 {
            break;
        }
        a.swap(p, up - 1); // (the pivot at up - 1)
        p = partition(a, lo, up, lt);
        if p - lo < up - p {
            if p > lo {
                aux(a, lo, p - 1, lt);
            }
            lo = p + 1;
        } else {
            aux(a, p + 1, up, lt);
            if p == 0 {
                break;
            }
            up = p - 1;
        }
    }
}

fn partition<T, F: FnMut(&T, &T) -> bool>(a: &mut [T], lo: usize, up: usize, lt: &mut F) -> usize {
    let piv = up - 1;
    let mut i = lo;
    let mut j = up - 1;
    loop {
        i += 1;
        while lt(&a[i], &a[piv]) {
            if i == up - 1 {
                panic!("invalid order function for sorting");
            }
            i += 1;
        }
        j -= 1;
        while lt(&a[piv], &a[j]) {
            if j < i {
                panic!("invalid order function for sorting");
            }
            j -= 1;
        }
        if j < i {
            a.swap(up - 1, i);
            return i;
        }
        a.swap(i, j);
    }
}

/// Lua's `a // b` and `a % b` on integers (floor division, the divisor's sign)
pub fn idiv(a: i64, b: i64) -> i64 {
    let q = a / b;
    if (a % b != 0) && ((a < 0) != (b < 0)) { q - 1 } else { q }
}
pub fn imod(a: i64, b: i64) -> i64 {
    let r = a % b;
    if r != 0 && ((r < 0) != (b < 0)) { r + b } else { r }
}
/// Lua's `math.floor(x + 0.5)`
pub fn round(x: f64) -> f64 {
    (x + 0.5).floor()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sorts_like_lua() {
        // (the order of ties as Lua's: tools/check_lua_sort.py compares with Lua itself)
        let mut v: Vec<(i32, char)> = vec![(2, 'a'), (1, 'b'), (2, 'c'), (1, 'd'), (2, 'e'), (1, 'f'), (0, 'g')];
        lua_sort(&mut v, |a, b| a.0 < b.0);
        let keys: Vec<i32> = v.iter().map(|x| x.0).collect();
        assert_eq!(keys, vec![0, 1, 1, 1, 2, 2, 2]);
        let mut big: Vec<i64> = (0..500).map(|i| (i * 7919) % 503).collect();
        lua_sort(&mut big, |a, b| a < b);
        assert!(big.windows(2).all(|w| w[0] <= w[1]));
    }

    #[test]
    fn floor_division() {
        assert_eq!(idiv(-7, 2), -4);
        assert_eq!(imod(-7, 12), 5);
        assert_eq!(idiv(7, 2), 3);
    }
}

/// a map of a few integer keys (a bar's accidentals by staff position): a list, looked through
#[derive(Clone, Debug, Default)]
pub struct SmallMap(pub Vec<(i64, i64)>);
impl SmallMap {
    pub fn get(&self, k: &i64) -> Option<&i64> { self.0.iter().find(|e| e.0 == *k).map(|e| &e.1) }
    pub fn contains_key(&self, k: &i64) -> bool { self.0.iter().any(|e| e.0 == *k) }
    pub fn insert(&mut self, k: i64, v: i64) {
        match self.0.iter_mut().find(|e| e.0 == k) { Some(e) => e.1 = v, None => self.0.push((k, v)) }
    }
}
