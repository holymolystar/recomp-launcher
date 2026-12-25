// A small QR code maker, for the phone remote's address (QrCode.cs): byte mode, error correction level M, sizes 1
// to 6. The standard algorithm (ISO/IEC 18004), after Project Nayuki's QR Code generator (MIT licence).
const TOTAL: [usize; 7] = [0, 26, 44, 70, 100, 134, 172];
const ECC_PER_BLOCK: [usize; 7] = [0, 10, 16, 26, 18, 24, 16];
const BLOCKS: [usize; 7] = [0, 1, 1, 1, 2, 2, 4];
const ALIGN: [usize; 7] = [0, 0, 18, 22, 26, 30, 34];

/// the modules, [y][x] (true = dark), or None when the text is too long
pub fn make(text: &str) -> Option<Vec<Vec<bool>>> {
    let data = text.as_bytes();
    let mut ver = 1;
    while ver <= 6 && data.len() + 2 > TOTAL[ver] - ECC_PER_BLOCK[ver] * BLOCKS[ver] {
        ver += 1;
    }
    if ver > 6 {
        return None;
    }
    let capacity = TOTAL[ver] - ECC_PER_BLOCK[ver] * BLOCKS[ver];
    let mut bits: Vec<bool> = vec![];
    let put = |bits: &mut Vec<bool>, v: u32, n: usize| {
        for i in (0..n).rev() {
            bits.push((v >> i) & 1 != 0);
        }
    };
    put(&mut bits, 4, 4);
    put(&mut bits, data.len() as u32, 8);
    for &b in data {
        put(&mut bits, b as u32, 8);
    }
    let term = 4.min(capacity * 8 - bits.len());
    put(&mut bits, 0, term);
    while bits.len() % 8 != 0 {
        bits.push(false);
    }
    let mut pad = 0xECu32;
    while bits.len() < capacity * 8 {
        put(&mut bits, pad, 8);
        pad ^= 0xEC ^ 0x11;
    }
    let mut cw = vec![0u8; capacity];
    for (i, &b) in bits.iter().enumerate() {
        if b {
            cw[i >> 3] |= 1 << (7 - (i & 7));
        }
    }
    let all = interleave(&cw, ver);
    let size = ver * 4 + 17;
    let mut m = vec![vec![false; size]; size];
    let mut f = vec![vec![false; size]; size];
    fn set(m: &mut [Vec<bool>], f: &mut [Vec<bool>], x: usize, y: usize, dark: bool) {
        m[y][x] = dark;
        f[y][x] = true;
    }
    for i in 0..size {
        set(&mut m, &mut f, 6, i, i % 2 == 0);
        set(&mut m, &mut f, i, 6, i % 2 == 0);
    }
    for (cx, cy) in [(3i32, 3i32), (size as i32 - 4, 3), (3, size as i32 - 4)] {
        for dy in -4..=4i32 {
            for dx in -4..=4i32 {
                let (x, y) = (cx + dx, cy + dy);
                if x < 0 || y < 0 || x >= size as i32 || y >= size as i32 {
                    continue;
                }
                let d = dx.abs().max(dy.abs());
                set(&mut m, &mut f, x as usize, y as usize, d != 2 && d != 4);
            }
        }
    }
    if ver > 1 {
        let a = ALIGN[ver] as i32;
        for dy in -2..=2i32 {
            for dx in -2..=2i32 {
                set(&mut m, &mut f, (a + dx) as usize, (a + dy) as usize, dx.abs().max(dy.abs()) != 1);
            }
        }
    }
    format(&mut m, &mut f, size, 0);
    let mut bit = 0usize;
    let mut right = size as i32 - 1;
    while right >= 1 {
        if right == 6 {
            right = 5;
        }
        for vert in 0..size {
            for j in 0..2 {
                let x = (right - j) as usize;
                let up = ((right + 1) & 2) == 0;
                let y = if up { size - 1 - vert } else { vert };
                if f[y][x] || bit >= all.len() * 8 {
                    continue;
                }
                m[y][x] = (all[bit >> 3] >> (7 - (bit & 7))) & 1 != 0;
                bit += 1;
            }
        }
        right -= 2;
    }
    let (mut best, mut best_score) = (0, i64::MAX);
    for mask in 0..8 {
        apply_mask(&mut m, &f, size, mask);
        format(&mut m, &mut f, size, mask);
        let s = penalty(&m, size);
        if s < best_score {
            best_score = s;
            best = mask;
        }
        apply_mask(&mut m, &f, size, mask);
    }
    apply_mask(&mut m, &f, size, best);
    format(&mut m, &mut f, size, best);
    Some(m)
}
fn interleave(data: &[u8], ver: usize) -> Vec<u8> {
    let (n, ecc, raw) = (BLOCKS[ver], ECC_PER_BLOCK[ver], TOTAL[ver]);
    let short_count = n - raw % n;
    let short_len = raw / n;
    let gen = generator(ecc);
    let mut blocks = vec![];
    let mut k = 0;
    for i in 0..n {
        let len = short_len - ecc + if i < short_count { 0 } else { 1 };
        let dat = &data[k..k + len];
        k += len;
        let e = remainder(dat, &gen);
        let mut block = vec![0u8; short_len + 1];
        block[..len].copy_from_slice(dat);
        let bl = block.len();
        block[bl - ecc..].copy_from_slice(&e);
        blocks.push(block);
    }
    let mut r = vec![];
    for i in 0..blocks[0].len() {
        for (j, b) in blocks.iter().enumerate() {
            if i != short_len - ecc || j >= short_count {
                r.push(b[i]);
            }
        }
    }
    r
}
fn mul(x: u32, y: u32) -> u8 {
    let mut z: u32 = 0;
    for i in (0..8).rev() {
        z = (z << 1) ^ ((z >> 7) * 0x11D);
        z ^= ((y >> i) & 1) * x;
    }
    z as u8
}
fn generator(degree: usize) -> Vec<u8> {
    let mut r = vec![0u8; degree];
    r[degree - 1] = 1;
    let mut root = 1u32;
    for _ in 0..degree {
        for j in 0..degree {
            r[j] = mul(r[j] as u32, root);
            if j + 1 < degree {
                r[j] ^= r[j + 1];
            }
        }
        root = mul(root, 2) as u32;
    }
    r
}
fn remainder(data: &[u8], gen: &[u8]) -> Vec<u8> {
    let mut r = vec![0u8; gen.len()];
    for &b in data {
        let f = (b ^ r[0]) as u32;
        r.remove(0);
        r.push(0);
        for i in 0..r.len() {
            r[i] ^= mul(gen[i] as u32, f);
        }
    }
    r
}
fn format(m: &mut [Vec<bool>], f: &mut [Vec<bool>], size: usize, mask: usize) {
    let data = mask as u32; // level M is 00
    let mut rem = data;
    for _ in 0..10 {
        rem = (rem << 1) ^ ((rem >> 9) * 0x537);
    }
    let bits = ((data << 10) | rem) ^ 0x5412;
    let b = |i: usize| (bits >> i) & 1 != 0;
    let mut set = |x: usize, y: usize, d: bool| {
        m[y][x] = d;
        f[y][x] = true;
    };
    for i in 0..=5 {
        set(8, i, b(i));
    }
    set(8, 7, b(6));
    set(8, 8, b(7));
    set(7, 8, b(8));
    for i in 9..15 {
        set(14 - i, 8, b(i));
    }
    for i in 0..8 {
        set(size - 1 - i, 8, b(i));
    }
    for i in 8..15 {
        set(8, size - 15 + i, b(i));
    }
    set(8, size - 8, true);
}
fn apply_mask(m: &mut [Vec<bool>], f: &[Vec<bool>], size: usize, mask: usize) {
    for y in 0..size {
        for x in 0..size {
            if f[y][x] {
                continue;
            }
            let inv = match mask {
                0 => (x + y) % 2 == 0,
                1 => y % 2 == 0,
                2 => x % 3 == 0,
                3 => (x + y) % 3 == 0,
                4 => (x / 3 + y / 2) % 2 == 0,
                5 => x * y % 2 + x * y % 3 == 0,
                6 => (x * y % 2 + x * y % 3) % 2 == 0,
                _ => ((x + y) % 2 + x * y % 3) % 2 == 0,
            };
            if inv {
                m[y][x] = !m[y][x];
            }
        }
    }
}
fn penalty(m: &[Vec<bool>], size: usize) -> i64 {
    let mut p: i64 = 0;
    for pass in 0..2 {
        for a in 0..size {
            let mut run = 1;
            for b in 1..size {
                let (cur, prev) = if pass == 0 { (m[a][b], m[a][b - 1]) } else { (m[b][a], m[b - 1][a]) };
                if cur == prev {
                    run += 1;
                    if run == 5 {
                        p += 3;
                    } else if run > 5 {
                        p += 1;
                    }
                } else {
                    run = 1;
                }
            }
        }
    }
    let mut dark = 0i64;
    for y in 0..size {
        for x in 0..size {
            if m[y][x] {
                dark += 1;
            }
            if x < size - 1 && y < size - 1 && m[y][x] == m[y][x + 1] && m[y][x] == m[y + 1][x] && m[y][x] == m[y + 1][x + 1] {
                p += 3;
            }
        }
    }
    let total = (size * size) as i64;
    p += ((dark * 20 - total * 10).abs() + total - 1) / total * 10;
    p
}

#[cfg(test)]
mod tests {
    #[test]
    fn sizes() {
        assert_eq!(super::make("http://192.168.1.20:8770/?pin=123456").map(|m| m.len()), Some(29));
        assert!(super::make(&"x".repeat(200)).is_none());
    }
}
