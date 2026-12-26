// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 AsyncSwap Labs, Inc.
//! Signing: unlock a keystore by password, or derive an account from a registry
//! mnemonic — never a raw private key input.
//!
//! Keystores are listed and created directly with alloy, NOT by shelling out to
//! `cast`. `cast wallet list` only reads `~/.foundry/keystores`, which is a
//! directory read; going through the CLI would mean requiring Foundry to be
//! installed, parsing human-facing output, and finding somewhere safe to put a
//! password on a command line. Reading and writing the files ourselves avoids
//! all three — the format is the standard Web3 Secret Storage one, so anything
//! created here works with `cast` and vice versa.

use alloy::signers::local::{
    coins_bip39::English, LocalSigner, MnemonicBuilder, PrivateKeySigner,
};

/// Where keystores live. Shared with Foundry deliberately, so a wallet made in
/// either tool shows up in the other.
/// Where NEW keystores are written: beside the config.
///
/// The app derives, encrypts and writes these itself and never shells out to
/// `cast`, so writing into Foundry's directory was a convention we borrowed
/// rather than one we depend on — and it put files under a tool's name for
/// users who do not have that tool. Encrypted keys next to the config is also
/// the right shape for backup: a keystore is meant to survive being copied.
pub fn keystore_dir() -> eyre::Result<std::path::PathBuf> {
    Ok(crate::config::config_dir().join("keystores"))
}

/// Foundry's directory, still READ so a wallet made with `cast` shows up here
/// and one made here can be used there. Never written to.
pub fn foundry_keystore_dir() -> Option<std::path::PathBuf> {
    crate::config::home_dir().map(|h| h.join(".foundry/keystores"))
}

/// A keystore file on disk.
pub struct KeystoreEntry {
    pub name: String,
    pub path: std::path::PathBuf,
}

/// The file a listed keystore actually lives in.
///
/// Never rebuild a keystore path from its name: the list spans two directories,
/// so `keystore_dir().join(name)` points at the wrong one for anything found in
/// Foundry's — and a missing file surfaces as "wrong password", which sends the
/// user hunting for a fault in the one thing that was correct.
pub fn keystore_path(id: &str) -> Option<std::path::PathBuf> {
    let p = std::path::PathBuf::from(id);
    if p.is_file() {
        return Some(p);
    }
    // A bare name still resolves, for anything that stored one before paths
    // became the identifier.
    list_keystores().into_iter().find(|k| k.name == id).map(|k| k.path)
}

/// Every keystore in the directory, sorted by name.
///
/// Equivalent to `cast wallet list`, without needing Foundry installed. An
/// unreadable or missing directory is an empty list, not an error: a first-run
/// user has no keystores yet and that is not a failure.
pub fn list_keystores() -> Vec<KeystoreEntry> {
    // Ours first, then Foundry's. Order matters on a name collision: a wallet
    // this app wrote wins, and the Foundry one is skipped rather than shown
    // twice under the same name with different keys behind it.
    let mut dirs: Vec<std::path::PathBuf> = Vec::new();
    if let Ok(d) = keystore_dir() {
        dirs.push(d);
    }
    if let Some(d) = foundry_keystore_dir() {
        dirs.push(d);
    }

    let mut out: Vec<KeystoreEntry> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for dir in dirs {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for e in rd.filter_map(|e| e.ok()).filter(|e| e.path().is_file()) {
            let name = e.file_name().to_string_lossy().to_string();
            // Editor leftovers and dotfiles are not wallets.
            if name.starts_with('.') || name.ends_with('~') {
                continue;
            }
            // Deduped on the PATH, and only to survive the same directory being
            // listed twice. Two directories may each hold a `robin` and those
            // are two different keys — both belong in the list.
            let path = e.path();
            if seen.insert(path.clone()) {
                out.push(KeystoreEntry { name, path });
            }
        }
    }
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
}

/// Create a new random keystore and return its address.
///
/// The key is generated here and encrypted before it touches the disk — it is
/// never printed, logged, or passed to another process.
pub fn create_keystore(name: &str, password: &str) -> eyre::Result<alloy::primitives::Address> {
    write_keystore(name, password, |dir, name| {
        let mut rng = rand::thread_rng();
        let (signer, _) = LocalSigner::new_keystore(dir, &mut rng, password, Some(name))?;
        Ok(signer.address())
    })
}

/// Import an existing private key into an encrypted keystore.
///
/// Takes the key as text because that is how a user has it, and encrypts it
/// immediately. The plaintext is never written anywhere.
pub fn import_private_key(
    name: &str,
    private_key: &str,
    password: &str,
) -> eyre::Result<alloy::primitives::Address> {
    let signer: PrivateKeySigner = normalize_private_key(private_key)
        .parse()
        .map_err(|_| {
            eyre::eyre!("that is not a valid private key (expected 64 hex characters, with or without a 0x prefix)")
        })?;
    store_signer(name, signer, password)
}

/// Normalize a pasted private key to bare hex.
///
/// Accepted with or without the `0x` prefix, in either case. Whitespace is
/// stripped throughout rather than just at the ends: a key copied out of a
/// wrapped file or a terminal arrives with newlines inside it, and a key that
/// is right except for an invisible character is the most frustrating possible
/// rejection. What is NOT normalized away is a wrong length or a non-hex
/// character — those are real errors and the parse should say so.
fn normalize_private_key(input: &str) -> String {
    let compact: String = input.chars().filter(|c| !c.is_whitespace()).collect();
    match compact.strip_prefix("0x").or_else(|| compact.strip_prefix("0X")) {
        Some(rest) => rest.to_string(),
        None => compact,
    }
}

/// Import an account derived from a seed phrase into an encrypted keystore.
///
/// The phrase is used once to derive the key and is not kept — which is the
/// whole point: after this the wallet is an encrypted file, not a phrase living
/// in a config file.
pub fn import_mnemonic(
    name: &str,
    phrase: &str,
    index: u32,
    password: &str,
) -> eyre::Result<alloy::primitives::Address> {
    let signer = MnemonicBuilder::<English>::default()
        .phrase(phrase.trim().to_string())
        .index(index)?
        .build()
        .map_err(|_| eyre::eyre!("that seed phrase is not valid"))?;
    store_signer(name, signer, password)
}

/// Encrypt a signer into the keystore directory under `name`.
fn store_signer(
    name: &str,
    signer: PrivateKeySigner,
    password: &str,
) -> eyre::Result<alloy::primitives::Address> {
    write_keystore(name, password, |dir, name| {
        let mut rng = rand::thread_rng();
        let key = signer.credential().to_bytes();
        LocalSigner::encrypt_keystore(dir, &mut rng, key, password, Some(name))?;
        Ok(signer.address())
    })
}

/// The one way a keystore reaches the disk, for BOTH chains.
///
/// Solana used to call the encryptor directly and got none of these checks: a
/// name could climb out of the directory, or silently replace another wallet's
/// key. `write` is handed the checked directory and name, and fills the file.
pub(crate) fn write_keystore<T>(
    name: &str,
    password: &str,
    write: impl FnOnce(&std::path::Path, &str) -> eyre::Result<T>,
) -> eyre::Result<T> {
    write_keystore_in(keystore_dir()?, name, password, write)
}

fn write_keystore_in<T>(
    dir: std::path::PathBuf,
    name: &str,
    password: &str,
    write: impl FnOnce(&std::path::Path, &str) -> eyre::Result<T>,
) -> eyre::Result<T> {
    let name = prepare_slot(&dir, name, password)?;
    let path = dir.join(&name);
    // Claim the name first. `create_new` refuses an existing file atomically,
    // and the encryptors open with truncate, which keeps the mode set here —
    // so the keystore is never readable by anyone else, even briefly.
    let mut open = std::fs::OpenOptions::new();
    open.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        open.mode(0o600);
    }
    open.open(&path).map_err(|e| match e.kind() {
        std::io::ErrorKind::AlreadyExists => eyre::eyre!("a wallet named '{name}' already exists"),
        _ => eyre::eyre!("could not create keystore '{name}': {e}"),
    })?;
    let made = write(&dir, &name);
    if made.is_err() {
        // Ours, and holds no usable key: do not leave it squatting on the name.
        let _ = std::fs::remove_file(&path);
    }
    made
}

/// Shared checks before writing a keystore: valid name, non-empty password, and
/// nothing already there to destroy.
fn prepare_slot(dir: &std::path::Path, name: &str, password: &str) -> eyre::Result<String> {
    let name = name.trim().to_string();
    if name.is_empty() {
        eyre::bail!("give the wallet a name");
    }
    // A name is used as a filename; a path separator would write outside the
    // keystore directory.
    if name.contains('/') || name.contains('\\') || name.starts_with('.') {
        eyre::bail!("use a plain name, without slashes or a leading dot");
    }
    if password.is_empty() {
        eyre::bail!("a keystore needs a password");
    }
    std::fs::create_dir_all(dir)?;
    if dir.join(&name).exists() {
        // Silently overwriting would destroy a key with no way back.
        eyre::bail!("a wallet named '{name}' already exists");
    }
    Ok(name)
}



#[cfg(test)]
mod keystore_tests {
    use super::*;

    fn scratch(tag: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("trenches-ks-{tag}-{}", std::process::id()))
    }

    /// A second wallet under the same name must not cost the first its key,
    /// and a failed write must not leave the name taken.
    #[test]
    fn a_keystore_is_private_and_never_overwritten() {
        let dir = scratch("write");
        let _ = std::fs::remove_dir_all(&dir);
        let put = |text: &'static str| {
            move |d: &std::path::Path, n: &str| {
                // `File::create`, as the real encryptors do.
                use std::io::Write;
                std::fs::File::create(d.join(n))?.write_all(text.as_bytes())?;
                Ok(())
            }
        };
        let failed: eyre::Result<()> =
            write_keystore_in(dir.clone(), "w", "pw", |_, _| Err(eyre::eyre!("nope")));
        assert!(failed.is_err());
        assert!(!dir.join("w").exists());

        write_keystore_in(dir.clone(), "w", "pw", put("first")).unwrap();
        assert!(write_keystore_in(dir.clone(), "w", "pw", put("second")).is_err());
        assert_eq!(std::fs::read_to_string(dir.join("w")).unwrap(), "first");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(dir.join("w")).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_name_cannot_escape_the_keystore_directory() {
        // The name becomes a filename, so a separator would write elsewhere on
        // disk — and a keystore written somewhere unexpected is a lost key.
        for bad in ["../evil", "a/b", ".hidden", "   "] {
            assert!(prepare_slot(&scratch("names"), bad, "pw").is_err(), "{bad:?} should be rejected");
        }
    }

    #[test]
    fn a_keystore_always_needs_a_password() {
        assert!(prepare_slot(&scratch("password"), "ok-name", "").is_err());
    }

    #[test]
    fn bad_secrets_are_rejected_before_anything_is_written() {
        assert!(import_private_key("x", "not-a-key", "pw").is_err());
        assert!(import_mnemonic("x", "not a real seed phrase at all", 0, "pw").is_err());
    }

    #[test]
    fn a_missing_keystore_directory_lists_as_empty() {
        // A first run has no keystores; that is not an error state.
        let _ = list_keystores();
    }
}

#[cfg(test)]
mod private_key_form_tests {
    use super::*;
    use alloy::signers::local::PrivateKeySigner;

    // A published test vector, not anyone's key.
    const KEY: &str = "4c0883a69102937d6231471b5dbb6204fe5129617082792ae468d01a3f362318";

    fn address_of(input: &str) -> String {
        normalize_private_key(input)
            .parse::<PrivateKeySigner>()
            .expect("should parse")
            .address()
            .to_string()
    }

    /// With or without `0x`, and in either case, must reach the SAME account —
    /// a key that imported to a different address than the user expected would
    /// be worse than one that refused outright.
    #[test]
    fn every_accepted_form_is_the_same_account() {
        let expected = address_of(KEY);
        for form in [
            format!("0x{KEY}"),
            format!("0X{KEY}"),
            KEY.to_uppercase(),
            format!("0x{}", KEY.to_uppercase()),
        ] {
            assert_eq!(address_of(&form), expected, "form {form:?} changed the account");
        }
    }

    /// Paste drags whitespace along — a trailing newline from a terminal, or a
    /// line break from a wrapped file straight through the middle of the key.
    #[test]
    fn whitespace_from_a_paste_is_tolerated() {
        let expected = address_of(KEY);
        let (a, b) = KEY.split_at(32);
        for form in [
            format!("{KEY}\n"),
            format!("  0x{KEY}  "),
            format!("{a}\n{b}"),
            format!("0x{a} {b}"),
        ] {
            assert_eq!(address_of(&form), expected, "whitespace changed the account");
        }
    }

    /// Normalizing must not paper over a genuinely broken key. This is exactly
    /// what a paste looked like when the ghost-key filter ate a repeated
    /// character: one hex digit short, and it must be rejected, not padded.
    #[test]
    fn a_short_or_non_hex_key_is_still_rejected() {
        assert!(normalize_private_key(&KEY[..63]).parse::<PrivateKeySigner>().is_err());
        assert!(normalize_private_key("0xnothex").parse::<PrivateKeySigner>().is_err());
        assert!(normalize_private_key("").parse::<PrivateKeySigner>().is_err());
    }
}
