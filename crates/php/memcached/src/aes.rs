//! libhashkit's encryption (hashkit_encrypt / hashkit_decrypt, libhashkit/aes.cc of
//! libmemcached-awesome 1.1 built without OpenSSL, as the reference build is): AES-256 in ECB mode
//! with PKCS#7 padding, the key folded into 32 bytes by XOR.

const SBOX: [u8; 256] = {
    let mut s = [0u8; 256];
    // the S-box from the multiplicative inverse in GF(2^8) and the affine transform
    let mut p: u8 = 1;
    let mut q: u8 = 1;
    loop {
        // p * 3
        p = p ^ (p << 1) ^ if p & 0x80 != 0 { 0x1b } else { 0 };
        // q / 3
        q ^= q << 1;
        q ^= q << 2;
        q ^= q << 4;
        if q & 0x80 != 0 {
            q ^= 0x09;
        }
        let x = q ^ q.rotate_left(1) ^ q.rotate_left(2) ^ q.rotate_left(3) ^ q.rotate_left(4);
        s[p as usize] = x ^ 0x63;
        if p == 1 {
            break;
        }
    }
    s[0] = 0x63;
    s
};

const INV_SBOX: [u8; 256] = {
    let mut inv = [0u8; 256];
    let mut i = 0;
    while i < 256 {
        inv[SBOX[i] as usize] = i as u8;
        i += 1;
    }
    inv
};

fn xtime(x: u8) -> u8 {
    (x << 1) ^ if x & 0x80 != 0 { 0x1b } else { 0 }
}

fn mul(mut a: u8, mut b: u8) -> u8 {
    let mut r = 0;
    while b != 0 {
        if b & 1 != 0 {
            r ^= a;
        }
        a = xtime(a);
        b >>= 1;
    }
    r
}

/// an expanded AES-256 key (15 round keys)
#[derive(Clone)]
pub struct Key {
    round_keys: [[u8; 16]; 15],
}

impl Key {
    /// aes_create_key(): the key bytes XORed over a zeroed 32 byte key, wrapping around
    pub fn new(key: &[u8]) -> Key {
        let mut k = [0u8; 32];
        for (i, b) in key.iter().enumerate() {
            k[i % 32] ^= b;
        }
        // rijndaelKeySetupEnc() for 256 bits: Nk 8, Nr 14
        let mut w = [[0u8; 4]; 60];
        for i in 0..8 {
            w[i].copy_from_slice(&k[i * 4..i * 4 + 4]);
        }
        let mut rcon: u8 = 1;
        for i in 8..60 {
            let mut t = w[i - 1];
            if i % 8 == 0 {
                t = [SBOX[t[1] as usize] ^ rcon, SBOX[t[2] as usize], SBOX[t[3] as usize], SBOX[t[0] as usize]];
                rcon = xtime(rcon);
            } else if i % 8 == 4 {
                t = [SBOX[t[0] as usize], SBOX[t[1] as usize], SBOX[t[2] as usize], SBOX[t[3] as usize]];
            }
            for j in 0..4 {
                w[i][j] = w[i - 8][j] ^ t[j];
            }
        }
        let mut round_keys = [[0u8; 16]; 15];
        for (r, rk) in round_keys.iter_mut().enumerate() {
            for c in 0..4 {
                rk[c * 4..c * 4 + 4].copy_from_slice(&w[r * 4 + c]);
            }
        }
        Key { round_keys }
    }

    fn encrypt_block(&self, block: &mut [u8; 16]) {
        add_round_key(block, &self.round_keys[0]);
        for r in 1..15 {
            for b in block.iter_mut() {
                *b = SBOX[*b as usize];
            }
            shift_rows(block);
            if r != 14 {
                mix_columns(block);
            }
            add_round_key(block, &self.round_keys[r]);
        }
    }

    fn decrypt_block(&self, block: &mut [u8; 16]) {
        add_round_key(block, &self.round_keys[14]);
        for r in (0..14).rev() {
            inv_shift_rows(block);
            for b in block.iter_mut() {
                *b = INV_SBOX[*b as usize];
            }
            add_round_key(block, &self.round_keys[r]);
            if r != 0 {
                inv_mix_columns(block);
            }
        }
    }

    /// aes_encrypt(): every full block, then a last block padded with the pad length (a full block
    /// of padding for a length that is a multiple of 16)
    pub fn encrypt(&self, data: &[u8]) -> Vec<u8> {
        let pad = 16 - data.len() % 16;
        let mut out = Vec::with_capacity(data.len() + pad);
        out.extend_from_slice(data);
        out.resize(data.len() + pad, pad as u8);
        for chunk in out.chunks_exact_mut(16) {
            let block: &mut [u8; 16] = chunk.try_into().unwrap();
            self.encrypt_block(block);
        }
        out
    }

    /// aes_decrypt(): None for no data, a length that isn't whole blocks, or a pad length over 16
    /// (the padding bytes themselves aren't checked)
    pub fn decrypt(&self, data: &[u8]) -> Option<Vec<u8>> {
        if data.is_empty() || data.len() % 16 != 0 {
            return None;
        }
        let mut out = data.to_vec();
        for chunk in out.chunks_exact_mut(16) {
            let block: &mut [u8; 16] = chunk.try_into().unwrap();
            self.decrypt_block(block);
        }
        let pad = *out.last().unwrap() as usize;
        if pad > 16 {
            return None;
        }
        out.truncate(out.len() - pad);
        Some(out)
    }
}

fn add_round_key(block: &mut [u8; 16], rk: &[u8; 16]) {
    for (b, k) in block.iter_mut().zip(rk) {
        *b ^= k;
    }
}

// the state is column-major: byte r + 4c is row r of column c
fn shift_rows(s: &mut [u8; 16]) {
    let t = *s;
    for r in 1..4 {
        for c in 0..4 {
            s[r + 4 * c] = t[r + 4 * ((c + r) % 4)];
        }
    }
}

fn inv_shift_rows(s: &mut [u8; 16]) {
    let t = *s;
    for r in 1..4 {
        for c in 0..4 {
            s[r + 4 * ((c + r) % 4)] = t[r + 4 * c];
        }
    }
}

fn mix_columns(s: &mut [u8; 16]) {
    for c in 0..4 {
        let a = [s[4 * c], s[4 * c + 1], s[4 * c + 2], s[4 * c + 3]];
        s[4 * c] = mul(a[0], 2) ^ mul(a[1], 3) ^ a[2] ^ a[3];
        s[4 * c + 1] = a[0] ^ mul(a[1], 2) ^ mul(a[2], 3) ^ a[3];
        s[4 * c + 2] = a[0] ^ a[1] ^ mul(a[2], 2) ^ mul(a[3], 3);
        s[4 * c + 3] = mul(a[0], 3) ^ a[1] ^ a[2] ^ mul(a[3], 2);
    }
}

fn inv_mix_columns(s: &mut [u8; 16]) {
    for c in 0..4 {
        let a = [s[4 * c], s[4 * c + 1], s[4 * c + 2], s[4 * c + 3]];
        s[4 * c] = mul(a[0], 14) ^ mul(a[1], 11) ^ mul(a[2], 13) ^ mul(a[3], 9);
        s[4 * c + 1] = mul(a[0], 9) ^ mul(a[1], 14) ^ mul(a[2], 11) ^ mul(a[3], 13);
        s[4 * c + 2] = mul(a[0], 13) ^ mul(a[1], 9) ^ mul(a[2], 14) ^ mul(a[3], 11);
        s[4 * c + 3] = mul(a[0], 11) ^ mul(a[1], 13) ^ mul(a[2], 9) ^ mul(a[3], 14);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> Vec<u8> {
        (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
    }

    #[test]
    fn fips197_vector() {
        // FIPS-197 C.3 (AES-256)
        let k = Key::new(&hex("000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f"));
        let mut b: [u8; 16] = hex("00112233445566778899aabbccddeeff").try_into().unwrap();
        k.encrypt_block(&mut b);
        assert_eq!(b.to_vec(), hex("8ea2b7ca516745bfeafc49904b496089"));
        k.decrypt_block(&mut b);
        assert_eq!(b.to_vec(), hex("00112233445566778899aabbccddeeff"));
    }

    #[test]
    fn as_libhashkit() {
        // what the reference PHP stored with setEncodingKey('secret')
        let k = Key::new(b"secret");
        assert_eq!(k.encrypt(b"hello"), hex("210ca09eb642ea37730c780a7e4304ec"));
        assert_eq!(k.encrypt(&[b'x'; 16]), hex("852a388295685f96884233c0d2a2b2ae7ee6a37b9deedbdc15dbd8d2b3c8e239"));
        assert_eq!(k.decrypt(&hex("210ca09eb642ea37730c780a7e4304ec")).unwrap(), b"hello");
        assert_eq!(k.decrypt(b"abc"), None);
    }
}
