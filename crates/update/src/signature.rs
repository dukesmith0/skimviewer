//! Who made a release. The key for that is not on GitHub, so whoever gets into the account there cannot send anybody a version.

use crate::github::sum;
use crate::install::{Failed, digest};
use skimview_core::update::{DAMAGED, UNSIGNED};
use skimview_core::{PRODUCT, Version};
use windows::Win32::Security::Cryptography::{
    BCRYPT_ECCPUBLIC_BLOB, BCRYPT_ECDSA_P256_ALG_HANDLE, BCRYPT_ECDSA_PUBLIC_P256_MAGIC, BCRYPT_FLAGS, BCRYPT_KEY_HANDLE, BCryptDestroyKey, BCryptImportKeyPair, BCryptVerifySignature,
};

/// The public halves of the owner's keys, made by `just new-keys`: the one in use, and a spare in another place. If one is lost
/// or stolen, the other one signs the version that replaces it.
pub const KEYS: [&str; 2] = [
    "ad486d591056aa5260afa7ab1c9a0cdccb2f0ad5081ac5047bc02851193123f559b6aa9a8c2d48151851c24f9ef3c2c9bd1de4037cc8e1c0224420f5abac551d",
    "0d8345ad608111a3a28d1215c2a4aac6db21c98a8c4e10a2bb1def331b75150ccdb5ccab1a7d886301a056b9794cbd1fa15b08dcc7cb70594af91551f97943b2",
];

/// The SHA-256 that this file must have, from a list that one of our keys has signed for this version. Without the version,
/// somebody could publish an old release once more as a new one.
pub fn signed_sum(keys: &[&str], list: &[u8], file: &str, new: Version, signature: &[u8]) -> Result<String, Failed> {
    if !keys.iter().any(|key| by(key, list, new, signature)) {
        return Err(UNSIGNED);
    }
    sum(list, file).ok_or(DAMAGED)
}

fn by(key: &str, list: &[u8], [a, b, c]: Version, signature: &[u8]) -> bool {
    let Some(signature) = std::str::from_utf8(signature).ok().and_then(|text| bytes(text.trim_ascii_end())) else { return false };
    let Some(key) = imported(key) else { return false };
    let signed = [format!("{PRODUCT} {a}.{b}.{c}\n").as_bytes(), list].concat();
    // SAFETY: the key is valid until it is destroyed, once. The rest is plain memory, and it knows how long that is.
    unsafe {
        let right = BCryptVerifySignature(key, None, &digest(&signed), &signature, BCRYPT_FLAGS(0)).is_ok();
        let _ = BCryptDestroyKey(key);
        right
    }
}

/// What Windows makes of a public key, if it is one. The caller destroys it.
fn imported(key: &str) -> Option<BCRYPT_KEY_HANDLE> {
    let point = bytes(key)?;
    let blob = [&BCRYPT_ECDSA_PUBLIC_P256_MAGIC.to_le_bytes()[..], &32u32.to_le_bytes(), &point].concat();
    let mut key = BCRYPT_KEY_HANDLE::default();
    // SAFETY: plain memory, and it knows how long that is.
    unsafe { BCryptImportKeyPair(BCRYPT_ECDSA_P256_ALG_HANDLE, None, BCRYPT_ECCPUBLIC_BLOB, &mut key, &blob, 0) }.is_ok().then_some(key)
}

/// A key and a signature are both two numbers of 32 bytes.
fn bytes(hex: &str) -> Option<[u8; 64]> {
    let digits: Vec<u8> = hex.chars().map(|digit| digit.to_digit(16).map(|digit| digit as u8)).collect::<Option<_>>()?;
    let pairs: Vec<u8> = digits.chunks(2).map(|pair| pair[0] << 4 | pair.get(1).unwrap_or(&0)).collect();
    (digits.len() == 128).then(|| pairs.try_into().ok())?
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Made with OpenSSL, as `just publish` does it. Nobody has the other half of these keys any more.
    const A: &str = "5ba26ba49707414914753961e42e9b9eb13197820480dda4457707c718440dec05e0594dead0b59b73012a8971218b6920ea129b1876b4a5b718ece896b6e3ae";
    const B: &str = "354d6368cffe6db09c5806df012bbbe0419f2b44357e7aea69923a60d60c01539a3b7d63a7bbd759d3d6763598090d8498fb78be619849c351fc1810111a18bc";
    const BY_A: &str = "267830bd05e0307d8652ca06f71ddae8034335a65bbdb88c597287f3556ec9cb39b8039555b4b6b1553d2b4b0aba46d0a32183783dc2b5075c63c6e8367c91cb";
    const BY_B: &str = "e8474464c5b5b9feaee40600c5598d40e7fa8b9883e3232359cd9adf131e431c7a9244926ff722fa5e71279e496865eba3a69835f6cfe0e1a8676b207ea142b6";

    fn list() -> String {
        format!("{}  SkimViewer-setup.exe\n{}  SkimViewer.msi\n", "0123456789abcdef".repeat(4), "fedcba9876543210".repeat(4))
    }

    #[test]
    fn only_the_right_key_for_that_very_list_and_version_counts() {
        let list = list();
        let by = |key, list: &str, new, signature: &str| by(key, list.as_bytes(), new, signature.as_bytes());
        assert!(by(A, &list, [1, 2, 3], BY_A));
        assert!(by(B, &list, [1, 2, 3], BY_B));
        assert!(by(A, &list, [1, 2, 3], &format!("{BY_A}\n")), "a file ends with a new line");
        assert!(!by(B, &list, [1, 2, 3], BY_A), "somebody else's key");
        assert!(!by(A, &list, [1, 2, 4], BY_A), "an old release that is sold as a new one");
        assert!(!by(A, &list.replacen('0', "1", 1), [1, 2, 3], BY_A), "another installer");
        assert!(!by(A, &format!("{list}\n"), [1, 2, 3], BY_A));
        for (nothing, why) in [("", "no signature"), (&BY_A[2..], "too short"), (&"0".repeat(128), "all zero"), (&"ä".repeat(64), "no hex"), (&format!("{BY_A}00"), "too long"), (&BY_A.replacen('2', "+", 1), "a sign")] {
            assert!(!by(A, &list, [1, 2, 3], nothing), "{why}");
        }
        for key in ["", "00", &"0".repeat(128), &"f".repeat(128)] {
            assert!(!by(key, &list, [1, 2, 3], BY_A), "{key} is no key");
        }
    }

    #[test]
    fn there_is_only_a_sum_with_the_signature_of_one_of_our_keys() {
        let sum = |keys: &[&str], signature: &str| signed_sum(keys, list().as_bytes(), "SkimViewer.msi", [1, 2, 3], signature.as_bytes());
        for signature in [BY_A, BY_B] {
            assert_eq!(sum(&[A, B], signature), Ok("fedcba9876543210".repeat(4)), "either key is enough");
            assert_eq!(sum(&KEYS, signature), Err(UNSIGNED), "not from the owner");
        }
        assert_eq!(sum(&[A, B], ""), Err(UNSIGNED));
    }

    #[test]
    fn both_keys_are_there() {
        for key in KEYS {
            assert!(imported(key).is_some(), "make them with `just new-keys`, and put both public halves in here: {key:?}");
        }
        assert_ne!(KEYS[0], KEYS[1], "a spare key is another one");
    }
}
