use super::*;
use sha2::{Digest, Sha256};

const COMPAT: &str = "mknkDesktopCats/win64/profile1/png1-8-31/slots12";
const SIGNATURE: &str = "4fe5f23d01ef913efcad71655930645d564034feb5687090976bd3211ef78102f9f4ba24387a732083acfc8acd8e5cc60404df78fb26e5583262b0b03d2fd52f";
fn fixture() -> String {
    format!("{COMPAT} 2.10.0 12345678 {} {SIGNATURE}\n", "ab".repeat(32))
}

#[test]
fn only_newer_compatible_complete_releases_are_eligible() {
    let input = fixture();
    let read = |s: &str| offer(s.as_bytes(), "2.9.9", |_, _| true);
    assert_eq!(
        read(&input),
        Ok(Some(Release {
            version: [2, 10, 0],
            bytes: 12345678,
            digest: [0xab; 32]
        }))
    );
    for version in ["2.9.9", "2.9.8", "1.20.0"] {
        assert_eq!(read(&input.replace("2.10.0", version)), Ok(None));
    }
    for version in [
        "02.10.0",
        "2.10",
        "2.10.0.0",
        "2.10.0-rc",
        "2.+10.0",
        "2.65536.0",
    ] {
        assert!(read(&input.replace("2.10.0", version)).is_err());
    }
    for (from, to) in [
        ("profile1", "profile2"),
        ("png1-8-31", "png1-8"),
        ("slots12", "slots8"),
        ("win64", "win32"),
        ("12345678", "0"),
        ("12345678", "33554433"),
        ("abab", "x1"),
        ("4fe5", "4feg"),
    ] {
        assert!(read(&input.replace(from, to)).is_err(), "{to}");
    }
    assert!(read(&input.repeat(2)).is_err());
    assert!(read(&input[..input.len() - 2]).is_err());
    assert!(offer(input.as_bytes(), "2.9.9", |_, _| false).is_err());
}

#[test]
fn mismatched_file_or_wrong_product_is_never_installed() {
    let mut exe = vec![0; 1024];
    exe[..2].copy_from_slice(b"MZ");
    exe[60] = 128;
    exe[128..134].copy_from_slice(b"PE\0\0\x64\x86");
    exe[152..154].copy_from_slice(&[0x0b, 2]);
    exe[220] = 2;
    let marker = format!("{COMPAT} 2.10.0\0");
    exe[400..400 + marker.len()].copy_from_slice(marker.as_bytes());
    let mut release = Release {
        version: [2, 10, 0],
        bytes: 1024,
        digest: Sha256::digest(&exe).into(),
    };
    assert!(release.matches(&exe));
    assert!(!release.matches(&exe[..1023]));
    exe[991] ^= 1;
    assert!(!release.matches(&exe));
    for index in [0, 60, 132, 153, 220, 401, 400 + marker.len() - 2] {
        exe[index] ^= 1;
        release.digest = Sha256::digest(&exe).into();
        assert!(!release.matches(&exe), "offset {index}");
        exe[index] ^= 1;
    }
}

#[cfg(all(windows, feature = "native"))]
#[test]
fn native_signature_covers_the_entire_record_and_is_bound_to_the_key() {
    let key=hex::<72>(b"454353312000000049ff064f4dcc7887f9cb12d5f2b70bad451a5c561d27d1f7d00e20b0f38170cbcf53aab8ec9e7554061b6e4facac7f95239f1b1189b05295145113bc1831ee38").unwrap();
    let input = fixture();
    let check = |s: &str| offer(s.as_bytes(), "2.9.9", |data, sig| verify(&key, data, sig));
    assert!(check(&input).unwrap().is_some());
    for (from, to) in [
        ("2.10.0", "2.11.0"),
        ("12345678", "12345679"),
        ("abab", "baba"),
        ("4fe5", "4fe6"),
    ] {
        assert!(check(&input.replace(from, to)).is_err());
    }
    assert!(
        offer(input.as_bytes(), "2.9.9", |data, sig| verify(
            KEY, data, sig
        ))
        .is_err()
    );
}
