"""The Ley random generator. SPEC row 65: a small fixed algorithm that every implementation (this prototype and the Rust
core) must reproduce bit for bit, so a seed means the same game everywhere, and a generator's whole state is four numbers
that a save can write down.

  seed text      "<project seed>:<stream name>"          (for example "1:dice" or "1:chance:scene:cave")
  start          FNV-1a 64-bit of the UTF-8 bytes, then SplitMix64 four times gives the four state words
  step           xoshiro256** (Blackman and Vigna)
  random()       (next() >> 11) * 2**-53                  a double in [0, 1)
  below(n)       unbiased by rejection: draw next() until it is below 2**64 - (2**64 % n), then take it modulo n
  randint(a,b)   a + below(b - a + 1)
  choice(items)  items[below(len)]
  shuffle(list)  from the end: for i = n-1 down to 1: swap list[i] with list[below(i + 1)]
  weighted(w)    r = random() * total, then the first index whose running total exceeds r (last index if none)

ln, exp and cos below use only + - * / and bit moves, which IEEE-754 makes identical everywhere (the C library's versions
are not), always in the same order of operations.
"""
import math
import struct

MASK = (1 << 64) - 1
LN2 = 0.6931471805599453
TWO_PI = 6.283185307179586


def fnv1a64(data: bytes) -> int:
    h = 0xCBF29CE484222325
    for b in data:
        h ^= b
        h = (h * 0x100000001B3) & MASK
    return h


def splitmix64(x):
    x = (x + 0x9E3779B97F4A7C15) & MASK
    z = x
    z = ((z ^ (z >> 30)) * 0xBF58476D1CE4E5B9) & MASK
    z = ((z ^ (z >> 27)) * 0x94D049BB133111EB) & MASK
    return x, z ^ (z >> 31)


def rotl(x, k):
    return ((x << k) | (x >> (64 - k))) & MASK


class LeyRandom:
    def __init__(self, seed_text: str):
        x = fnv1a64(seed_text.encode("utf-8"))
        s = []
        for _ in range(4):
            x, z = splitmix64(x)
            s.append(z)
        self.s = s

    def next(self):
        s = self.s
        result = (rotl((s[1] * 5) & MASK, 7) * 9) & MASK
        t = (s[1] << 17) & MASK
        s[2] ^= s[0]
        s[3] ^= s[1]
        s[1] ^= s[2]
        s[0] ^= s[3]
        s[2] ^= t
        s[3] = rotl(s[3], 45)
        return result

    def random(self):
        return (self.next() >> 11) * (1.0 / 9007199254740992.0)

    def below(self, n):
        if n <= 0:
            raise ValueError("below needs a positive number")
        limit = (1 << 64) - ((1 << 64) % n)
        while True:
            x = self.next()
            if x < limit:
                return x % n

    randrange = below

    def randint(self, a, b):
        return a + self.below(b - a + 1)

    def choice(self, items):
        return items[self.below(len(items))]

    def shuffle(self, items):
        for i in range(len(items) - 1, 0, -1):
            j = self.below(i + 1)
            items[i], items[j] = items[j], items[i]

    def weighted(self, weights):
        total = 0.0
        for w in weights:
            total += w
        r = self.random() * total
        run = 0.0
        for i, w in enumerate(weights):
            run += w
            if r < run:
                return i
        return len(weights) - 1

    def state(self):
        return list(self.s)


# ---- deterministic maths
def _frexp(x):
    """x > 0 -> (m, e) with x = m * 2**e and m in [0.5, 1). Bit moves only; handles subnormals."""
    bits = struct.unpack("<Q", struct.pack("<d", x))[0]
    e = (bits >> 52) & 0x7FF
    if e == 0:                      # subnormal: scale up first
        x *= 18014398509481984.0    # 2**54
        bits = struct.unpack("<Q", struct.pack("<d", x))[0]
        e = ((bits >> 52) & 0x7FF) - 54
    m_bits = (bits & ~(0x7FF << 52)) | (1022 << 52)
    return struct.unpack("<d", struct.pack("<Q", m_bits))[0], e - 1022


def _pow2(k):
    return struct.unpack("<d", struct.pack("<Q", (k + 1023) << 52))[0]


def ln(x):
    if not x > 0.0:
        raise ValueError("ln needs a positive number")
    m, e = _frexp(x)
    if m < 0.7071067811865476:
        m *= 2.0
        e -= 1
    z = (m - 1.0) / (m + 1.0)
    z2 = z * z
    term = z
    total = 0.0
    k = 1
    for _ in range(40):
        total += term / k
        term *= z2
        k += 2
    return e * LN2 + 2.0 * total


def exp(x):
    if x < -700.0:
        return 0.0
    if x > 700.0:
        raise OverflowError("exp is too large")
    k = int(math.floor(x / LN2 + 0.5))
    r = x - k * LN2
    term = 1.0
    total = 1.0
    for i in range(1, 30):
        term = term * r / i
        total += term
    if k < -1000:
        return total * _pow2(-1000) * _pow2(k + 1000)
    return total * _pow2(k)


def cos(x):
    n = math.floor(x / TWO_PI + 0.5)
    r = x - n * TWO_PI
    r2 = r * r
    term = 1.0
    total = 1.0
    for i in range(1, 20):
        term = -term * r2 / ((2 * i - 1) * (2 * i))
        total += term
    return total
