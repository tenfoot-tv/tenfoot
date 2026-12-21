//! QR Model 2, version 2-L, mask 0. Only uppercase numeric HTTP addresses.
const SIDE: usize = 25;

fn multiply(mut x: u8, mut y: u8) -> u8 {
    let mut result = 0;
    while y != 0 {
        if y & 1 != 0 {
            result ^= x;
        }
        y >>= 1;
        x = (x << 1) ^ if x & 128 != 0 { 0x1d } else { 0 };
    }
    result
}

fn codewords(address: &str) -> Option<Vec<u8>> {
    let alphabet = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ $%*+-./:";
    let digits = address
        .to_ascii_uppercase()
        .bytes()
        .map(|b| alphabet.iter().position(|&a| a == b))
        .collect::<Option<Vec<_>>>()?;
    if digits.len() > 47 {
        return None;
    }
    let mut bits: Vec<u8> = vec![];
    let mut append = |n: usize, count: usize| {
        for shift in (0..count).rev() {
            bits.push(((n >> shift) & 1) as u8);
        }
    };
    append(2, 4);
    append(digits.len(), 9);
    for pair in digits.chunks(2) {
        if pair.len() == 2 {
            append(pair[0] * 45 + pair[1], 11);
        } else {
            append(pair[0], 6);
        }
    }
    bits.resize((bits.len() + 4).div_ceil(8).min(34) * 8, 0);
    let mut data: Vec<u8> = bits.chunks(8).map(|chunk| chunk.iter().fold(0u8, |a, b| (a << 1) | *b)).collect();
    for pad in [0xec, 0x11].into_iter().cycle().take(34 - data.len()) {
        data.push(pad);
    }
    // One Reed-Solomon block with ten check bytes.
    let mut parity = [0u8; 10];
    for &byte in &data {
        let factor = byte ^ parity[0];
        parity.rotate_left(1);
        parity[9] = 0;
        for (slot, coef) in parity.iter_mut().zip([216, 194, 159, 111, 199, 94, 95, 113, 157, 193]) {
            *slot ^= multiply(factor, coef);
        }
    }
    data.extend(parity);
    Some(data)
}

pub fn matrix(address: &str) -> Option<Vec<bool>> {
    let bytes = codewords(address)?;
    let mut cells = [[None; SIDE]; SIDE];
    for i in 0..SIDE {
        cells[6][i] = Some(i % 2 == 0);
        cells[i][6] = Some(i % 2 == 0);
    }
    for (cx, cy, radius) in [(3usize, 3usize, 4), (21, 3, 4), (3, 21, 4), (18, 18, 2)] {
        for (y, row) in cells.iter_mut().enumerate() {
            for (x, cell) in row.iter_mut().enumerate() {
                let distance = x.abs_diff(cx).max(y.abs_diff(cy));
                if distance <= radius {
                    *cell = Some(if radius == 2 { distance != 1 } else { distance != 2 && distance != 4 });
                }
            }
        }
    }
    let format = |i: usize| Some((0x77c4usize >> i) & 1 != 0);
    for (i, row) in cells.iter_mut().take(6).enumerate() {
        row[8] = format(i);
    }
    cells[7][8] = format(6);
    cells[8][8] = format(7);
    cells[8][7] = format(8);
    for i in 9..15 {
        cells[8][14 - i] = format(i);
    }
    for i in 0..8 {
        cells[8][24 - i] = format(i);
    }
    for i in 8..15 {
        cells[10 + i][8] = format(i);
    }
    cells[17][8] = Some(true);
    let mut bit: usize = 0;
    let mut right: usize = 24;
    let mut up = true;
    while right > 0 {
        if right == 6 {
            right -= 1;
        }
        for line in 0..SIDE {
            let y = if up { 24 - line } else { line };
            for x in [right, right - 1] {
                if cells[y][x].is_none() {
                    let ink = bytes.get(bit / 8).is_some_and(|b| (b >> (7 - bit % 8)) & 1 != 0);
                    cells[y][x] = Some(ink ^ ((x + y) % 2 == 0));
                    bit += 1;
                }
            }
        }
        up = !up;
        right = right.saturating_sub(2);
    }
    debug_assert_eq!(bit, 359);
    Some(cells.into_iter().flatten().map(Option::unwrap_or_default).collect())
}
