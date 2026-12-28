//! The client side of Apple's sign-in proof: SRP-6a (RFC 5054, 2048-bit group,
//! SHA-256) over a password that is first strengthened with PBKDF2. It shows
//! Apple that we know the password without sending it.

use num_bigint::BigUint;
use sha2::{Digest, Sha256};

const N_HEX: &[u8] = b"AC6BDB41324A9A9BF166DE5E1389582FAF72B6651987EE07FC3192943DB56050\
A37329CBB4A099ED8193E0757767A13DD52312AB4B03310DCD7F48A9DA04FD50\
E8083969EDB767B0CF6095179A163AB3661A05FBD5FAAAE82918A9962F0B93B8\
55F97993EC975EEAA80D740ADBF4FF747359D041D5C33EA71D281E446B14773B\
CA97B43A23FB801676BD207A436C6481F1D2B9078717461A5B9D32E688F87748\
544523B524B0D57D5EA77A2775D2ECFA032CFBDBF52FB3786160279004E57AE6\
AF874E7303CE53299CCC041C7BC308D82A5698F3A8D0C38271AE35F8E9DBFBB6\
94B5C803D89F7AE435DE236D525F54759B65E372FCD68EF20FA7111F9E4AFF73";
const LENGTH: usize = 256;

/// How the password is prepared, as chosen by Apple for the account
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Protocol {
    S2k,
    S2kFo,
}

pub struct Client {
    n: BigUint,
    secret: BigUint,
    public: BigUint,
}

pub struct Challenge<'a> {
    pub protocol: Protocol,
    pub salt: &'a [u8],
    pub iterations: u32,
    pub server_public: &'a [u8],
}

/// `m1` proves the password to Apple; Apple can prove itself with `m2`.
pub struct Proof {
    pub m1: Vec<u8>,
    pub m2: Vec<u8>,
}

impl Client {
    pub fn new() -> Result<Self, getrandom::Error> {
        let mut secret = [0; LENGTH];
        getrandom::fill(&mut secret)?;
        Ok(Self::with_secret(&secret))
    }

    fn with_secret(secret: &[u8]) -> Self {
        let n = BigUint::parse_bytes(N_HEX, 16).expect("the constant is valid hex");
        let secret = BigUint::from_bytes_be(secret);
        let public = BigUint::from(2u8).modpow(&secret, &n);
        Self { n, secret, public }
    }

    pub fn public(&self) -> Vec<u8> {
        self.public.to_bytes_be()
    }

    /// Returns `None` if the server's value is unsafe to use.
    pub fn prove(&self, account: &str, password: &str, challenge: &Challenge) -> Option<Proof> {
        let n = &self.n;
        let g = BigUint::from(2u8);
        let server_public = BigUint::from_bytes_be(challenge.server_public);
        if &server_public % n == BigUint::ZERO {
            return None;
        }

        let key = derive_password(password, challenge);
        // Apple leaves the account name out here.
        let x = number(&[challenge.salt, &hash(&[b":", &key])]);
        let k = number(&[&n.to_bytes_be(), &pad(&g)]);
        let u = number(&[&pad(&self.public), &pad(&server_public)]);

        // (B - k * g^x) ^ (a + u * x); adding n keeps the difference positive
        let base = (&server_public % n + n - (k * g.modpow(&x, n)) % n) % n;
        let shared = base.modpow(&(&self.secret + u * x), n);
        let session_key = hash(&[&shared.to_bytes_be()]);

        let group: Vec<u8> = hash(&[&n.to_bytes_be()])
            .iter()
            .zip(hash(&[&pad(&g)]))
            .map(|(a, b)| a ^ b)
            .collect();
        let m1 = hash(&[
            &group,
            &hash(&[account.as_bytes()]),
            challenge.salt,
            &self.public.to_bytes_be(),
            &server_public.to_bytes_be(),
            &session_key,
        ]);
        let m2 = hash(&[&self.public.to_bytes_be(), &m1, &session_key]);
        Some(Proof { m1, m2 })
    }
}

fn derive_password(password: &str, challenge: &Challenge) -> [u8; 32] {
    let digest = hash(&[password.as_bytes()]);
    let input = match challenge.protocol {
        Protocol::S2k => digest,
        Protocol::S2kFo => digest
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
            .into_bytes(),
    };
    pbkdf2::pbkdf2_hmac_array::<Sha256, 32>(&input, challenge.salt, challenge.iterations)
}

fn hash(parts: &[&[u8]]) -> Vec<u8> {
    let mut hasher = Sha256::new();
    for part in parts {
        hasher.update(part);
    }
    hasher.finalize().to_vec()
}

fn number(parts: &[&[u8]]) -> BigUint {
    BigUint::from_bytes_be(&hash(parts))
}

fn pad(value: &BigUint) -> Vec<u8> {
    let bytes = value.to_bytes_be();
    let mut padded = vec![0; LENGTH.saturating_sub(bytes.len())];
    padded.extend(bytes);
    padded
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unhex(text: &str) -> Vec<u8> {
        (0..text.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
            .collect()
    }

    /// Expected values computed with the Python package `srp`.
    #[test]
    fn matches_reference_implementation() {
        let salt: Vec<u8> = (0..16).collect();
        let cases = [
            (
                Protocol::S2k,
                "490f1e8b1779a1af9aae52704428eb3e377e6aac9265fae64e9a2035d52809b1dac60d6e6d912841921305241ac64c4e70537fc2e9c2c26fa9d646f6c0b413ec8d9d27964d6caa51d99cf49039acbfd6e70aa450a24cf208fa4a5020981949bb966812c2e2760683d4a2ef1b45783b47fa2a6eaa5c111057483967e8b71984caead8dbf121bb8c157f2694a2697749fc31aa9ec5df56baec79cdf72a67eb076abe51b47c359b42ffca434f2f3b14767d45721f2ea60c85da3cf9434245a830d2782c5c961746a12879ca9509a6a19a6d84431ee1cdc134c3a712b967b9b85fa5496c8653ca5a014025f1ac21e0e613132ede2b392e92f1508a6071c45251a478",
                "e2b6c1b9d5cd8fc0be1a87e47b107e26e0a5a0557b7f5403b5f15cad2a0a948f",
                "d270bab2e186a9711cdb0e29cc9b080a240806ed11ea823dea314f1fd9807659",
            ),
            (
                Protocol::S2kFo,
                "182bfdd29056633434d112a401d7cccd67ce42d6bf68bc1cf26e5f2db2e7a4ba08afd33f92c9e8f943fa14846f7bcd5eb9f9fca1fcbc46a3d1b7652156c1b3602297937e7621c036f724f21c8c4eafee29e6c944c24c2578a0d251ced77adff3522cec19908048a61dc778f3d47b9f5f73c822a939f5bad0d2062079d2762095d08477aa7730d00739978dd64d3dd9e57ad3ca13d9b0d919213d7eb0ffec2d7727397325a4e0bff9693c1b8efb2375b1e47e7326814799eceda51dfe9bffa9af08c2a156fdb80104210d95f7e2c2ebf7608a5cdf455e417e1c59bac9c754f43d2bc020b0be3a49240ba88af91b24100c4fdb03a02dae658365a0030282a3c150",
                "abe05641e954795b4fdfe04e2d2b302cbc53a6d3c46fefdaaef2109d05bd1359",
                "a88534d2cfd4b33069aaa983fa6c885cfbbdafbc90e0cf94d146c25fcdbe6d72",
            ),
        ];
        let client = Client::with_secret(&[7; LENGTH]);
        for (protocol, server_public, m1, m2) in cases {
            let challenge = Challenge {
                protocol,
                salt: &salt,
                iterations: 1000,
                server_public: &unhex(server_public),
            };
            let proof = client
                .prove("me@example.com", "pässword", &challenge)
                .unwrap();
            assert_eq!(proof.m1, unhex(m1), "{protocol:?}");
            assert_eq!(proof.m2, unhex(m2), "{protocol:?}");
        }
    }

    #[test]
    fn rejects_an_unsafe_server_value() {
        let challenge = Challenge {
            protocol: Protocol::S2k,
            salt: b"salt",
            iterations: 1,
            server_public: &[0],
        };
        let client = Client::with_secret(&[7; LENGTH]);
        assert!(client.prove("a", "b", &challenge).is_none());
    }
}
