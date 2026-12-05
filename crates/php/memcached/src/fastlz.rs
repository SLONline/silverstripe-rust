//! FastLZ (fastlz/fastlz.c bundled with php-memcached, MIT, © Ariya Hidayat): the compression the
//! memcached extension uses by default (memcached.compression_type = fastlz). Level 1 below 64 KiB,
//! level 2 above; the decompressor reads the level from the first byte. FASTLZ_STRICT_ALIGN byte-wise
//! copies (the result is the same) and FASTLZ_SAFE bound checks.

const MAX_COPY: u32 = 32;
const MAX_LEN: u32 = 264; /* 256 + 8 */
const MAX_DISTANCE_1: u32 = 8192;
const MAX_DISTANCE_2: u32 = 8191;
const MAX_FARDISTANCE: u32 = 65535 + MAX_DISTANCE_2 - 1;

const HASH_LOG: u32 = 13;
const HASH_SIZE: usize = 1 << HASH_LOG;
const HASH_MASK: u32 = (HASH_SIZE as u32) - 1;

fn readu16(b: &[u8], p: usize) -> u32 {
    b[p] as u32 | (b[p + 1] as u32) << 8
}

fn hash(b: &[u8], p: usize) -> usize {
    let mut v = readu16(b, p);
    v ^= readu16(b, p + 1) ^ (v >> (16 - HASH_LOG));
    (v & HASH_MASK) as usize
}

/// fastlz_compress()
pub fn compress(input: &[u8]) -> Vec<u8> {
    // for short block, choose fastlz1
    if input.len() < 65536 {
        compress_level(1, input)
    } else {
        compress_level(2, input)
    }
}

/// fastlz_decompress(): None where the C function returns 0
pub fn decompress(input: &[u8], maxout: usize) -> Option<Vec<u8>> {
    // magic identifier for compression level
    let level = (*input.first()? >> 5) + 1;
    let out = match level {
        1 | 2 => decompress_level(level, input, maxout)?,
        // unknown level, trigger error
        _ => return None,
    };
    if out.is_empty() {
        None
    } else {
        Some(out)
    }
}

/// FASTLZ_COMPRESSOR (fastlz1_compress / fastlz2_compress)
pub fn compress_level(level: u8, input: &[u8]) -> Vec<u8> {
    let length = input.len();
    let ip_bound = length as isize - 2;
    let ip_limit = length as isize - 12;
    let mut out: Vec<u8> = Vec::with_capacity(length + length / 16 + 2);

    /* sanity check */
    if length < 4 {
        if length > 0 {
            /* create literal copy only */
            out.push((length - 1) as u8);
            out.extend_from_slice(input);
        }
        return out;
    }

    /* initializes hash table */
    let mut htab = vec![0usize; HASH_SIZE];

    /* we start with literal copy */
    let mut copy: u32 = 2;
    let mut ip: usize = 0;
    out.push((MAX_COPY - 1) as u8);
    out.push(input[0]);
    out.push(input[1]);
    ip += 2;

    /* main loop */
    while (ip as isize) < ip_limit {
        let mut reference: usize;
        let mut distance: u32;

        /* minimum match length */
        let mut len: u32 = 3;

        /* comparison starting-point */
        let anchor = ip;

        let mut matched = false;
        /* check for a run */
        if level == 2 && input[ip] == input[ip - 1] && readu16(input, ip - 1) == readu16(input, ip + 1) {
            distance = 1;
            reference = anchor - 1 + 3;
            matched = true;
        } else {
            /* find potential match */
            let hval = hash(input, ip);
            reference = htab[hval];

            /* calculate distance to the match */
            distance = (anchor - reference) as u32;

            /* update hash table */
            htab[hval] = anchor;

            /* is this a match? check the first 3 bytes */
            let far = if level == 1 { distance >= MAX_DISTANCE_1 } else { distance >= MAX_FARDISTANCE };
            let mut is_literal = distance == 0 || far;
            if !is_literal {
                for _ in 0..3 {
                    let (r, i) = (input[reference], input[ip]);
                    reference += 1;
                    ip += 1;
                    if r != i {
                        is_literal = true;
                        break;
                    }
                }
            }
            /* far, needs at least 5-byte match */
            if !is_literal && level == 2 && distance >= MAX_DISTANCE_2 {
                for _ in 0..2 {
                    let (i, r) = (input[ip], input[reference]);
                    ip += 1;
                    reference += 1;
                    if i != r {
                        is_literal = true;
                        break;
                    }
                }
                if !is_literal {
                    len += 2;
                }
            }
            if !is_literal {
                matched = true;
            }
        }

        if !matched {
            // literal:
            out.push(input[anchor]);
            ip = anchor + 1;
            copy += 1;
            if copy == MAX_COPY {
                copy = 0;
                out.push((MAX_COPY - 1) as u8);
            }
            continue;
        }

        // match: (the run check's `ip += 3` is this)
        /* last matched byte */
        ip = anchor + len as usize;

        /* distance is biased */
        distance -= 1;

        if distance == 0 {
            /* zero distance means a run */
            let x = input[ip - 1];
            while (ip as isize) < ip_bound {
                let r = input[reference];
                reference += 1;
                if r != x {
                    break;
                }
                ip += 1;
            }
        } else {
            loop {
                /* safe because the outer check against ip limit */
                let mut stop = false;
                for _ in 0..8 {
                    let (r, i) = (input[reference], input[ip]);
                    reference += 1;
                    ip += 1;
                    if r != i {
                        stop = true;
                        break;
                    }
                }
                if stop {
                    break;
                }
                while (ip as isize) < ip_bound {
                    let (r, i) = (input[reference], input[ip]);
                    reference += 1;
                    ip += 1;
                    if r != i {
                        break;
                    }
                }
                break;
            }
        }

        /* if we have copied something, adjust the copy count */
        if copy > 0 {
            /* copy is biased, '0' means 1 byte copy */
            let at = out.len() - copy as usize - 1;
            out[at] = (copy - 1) as u8;
        } else {
            /* back, to overwrite the copy count */
            out.pop();
        }

        /* reset literal counter */
        copy = 0;

        /* length is biased, '1' means a match of 3 bytes */
        ip -= 3;
        len = (ip - anchor) as u32;

        /* encode the match */
        if level == 2 {
            if distance < MAX_DISTANCE_2 {
                if len < 7 {
                    out.push(((len << 5) + (distance >> 8)) as u8);
                    out.push((distance & 255) as u8);
                } else {
                    out.push(((7 << 5) + (distance >> 8)) as u8);
                    len -= 7;
                    while len >= 255 {
                        out.push(255);
                        len -= 255;
                    }
                    out.push(len as u8);
                    out.push((distance & 255) as u8);
                }
            } else {
                /* far away, but not yet in the another galaxy... */
                distance -= MAX_DISTANCE_2;
                if len < 7 {
                    out.push(((len << 5) + 31) as u8);
                } else {
                    out.push(((7 << 5) + 31) as u8);
                    len -= 7;
                    while len >= 255 {
                        out.push(255);
                        len -= 255;
                    }
                    out.push(len as u8);
                }
                out.push(255);
                out.push((distance >> 8) as u8);
                out.push((distance & 255) as u8);
            }
        } else {
            while len > MAX_LEN - 2 {
                out.push(((7 << 5) + (distance >> 8)) as u8);
                out.push((MAX_LEN - 2 - 7 - 2) as u8);
                out.push((distance & 255) as u8);
                len -= MAX_LEN - 2;
            }

            if len < 7 {
                out.push(((len << 5) + (distance >> 8)) as u8);
                out.push((distance & 255) as u8);
            } else {
                out.push(((7 << 5) + (distance >> 8)) as u8);
                out.push((len - 7) as u8);
                out.push((distance & 255) as u8);
            }
        }

        /* update the hash at match boundary */
        let hval = hash(input, ip);
        htab[hval] = ip;
        ip += 1;
        let hval = hash(input, ip);
        htab[hval] = ip;
        ip += 1;

        /* assuming literal copy */
        out.push((MAX_COPY - 1) as u8);
    }

    /* left-over as literal copy */
    while (ip as isize) <= ip_bound + 1 {
        out.push(input[ip]);
        ip += 1;
        copy += 1;
        if copy == MAX_COPY {
            copy = 0;
            out.push((MAX_COPY - 1) as u8);
        }
    }

    /* if we have copied something, adjust the copy length */
    if copy > 0 {
        let at = out.len() - copy as usize - 1;
        out[at] = (copy - 1) as u8;
    } else {
        out.pop();
    }

    /* marker for fastlz2 */
    if level == 2 {
        out[0] |= 1 << 5;
    }

    out
}

/// FASTLZ_DECOMPRESSOR (fastlz1_decompress / fastlz2_decompress) with FASTLZ_SAFE: None where it
/// returns 0 (a bound is crossed)
pub fn decompress_level(level: u8, input: &[u8], maxout: usize) -> Option<Vec<u8>> {
    let ip_limit = input.len();
    let mut ip = 0usize;
    let mut out: Vec<u8> = Vec::with_capacity(maxout);
    let byte = |ip: &mut usize| -> Option<u32> {
        let b = *input.get(*ip)? as u32;
        *ip += 1;
        Some(b)
    };
    let mut ctrl = byte(&mut ip)? & 31;
    let mut lp = true;

    while lp {
        let op = out.len() as isize;
        let mut reference: isize = op;
        let mut len = ctrl >> 5;
        let mut ofs = (ctrl & 31) << 8;

        if ctrl >= 32 {
            len -= 1;
            reference -= ofs as isize;
            if level == 1 {
                if len == 7 - 1 {
                    len += byte(&mut ip)?;
                }
                reference -= byte(&mut ip)? as isize;
            } else {
                if len == 7 - 1 {
                    loop {
                        let code = byte(&mut ip)?;
                        len += code;
                        if code != 255 {
                            break;
                        }
                    }
                }
                let code = byte(&mut ip)?;
                reference -= code as isize;

                /* match from 16-bit distance */
                if code == 255 && ofs == (31 << 8) {
                    ofs = byte(&mut ip)? << 8;
                    ofs += byte(&mut ip)?;
                    reference = op - ofs as isize - MAX_DISTANCE_2 as isize;
                }
            }

            if op as usize + len as usize + 3 > maxout {
                return None;
            }
            if reference - 1 < 0 {
                return None;
            }

            if ip < ip_limit {
                ctrl = byte(&mut ip)?;
            } else {
                lp = false;
            }

            if reference == op {
                /* optimize copy for a run */
                let b = out[(reference - 1) as usize];
                for _ in 0..len + 3 {
                    out.push(b);
                }
            } else {
                /* copy from reference */
                let mut r = (reference - 1) as usize;
                for _ in 0..len + 3 {
                    let b = *out.get(r)?;
                    out.push(b);
                    r += 1;
                }
            }
        } else {
            ctrl += 1;
            if out.len() + ctrl as usize > maxout {
                return None;
            }
            if ip + ctrl as usize > ip_limit {
                return None;
            }
            out.extend_from_slice(&input[ip..ip + ctrl as usize]);
            ip += ctrl as usize;

            lp = ip < ip_limit;
            if lp {
                ctrl = byte(&mut ip)?;
            }
        }
    }

    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let mut seed = 1u32;
        for n in [0usize, 1, 3, 4, 13, 100, 2000, 5000, 70000, 200000] {
            let data: Vec<u8> = (0..n)
                .map(|i| {
                    seed = seed.wrapping_mul(1103515245).wrapping_add(12345);
                    if i % 7 < 4 { b"abcdefgh"[i % 8] } else { (seed >> 24) as u8 % 6 + b'a' }
                })
                .collect();
            let c = compress(&data);
            if n == 0 {
                assert!(c.is_empty());
                continue;
            }
            assert_eq!(decompress(&c, n).unwrap(), data, "n={n}");
            let run = vec![b'x'; n];
            assert_eq!(decompress(&compress(&run), n).unwrap(), run);
        }
    }
}
